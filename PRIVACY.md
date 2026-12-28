# Privacy Policy for Luminous Music Player / Politique de confidentialité / Datenschutzerklärung / Política de privacidad / Informativa sulla privacy / Политика конфиденциальности / Політика конфіденційності / Política de Privacidade / गोपनीयता नीति / 隐私政策 / سياسة الخصوصية

[English](#english) • [Français](#français) • [Deutsch](#deutsch) • [Español](#español) • [Italiano](#italiano) • [Русский](#русский) • [Українська](#українська) • [Português](#português) • [हिन्दी](#हिन्दी) • [简体中文](#简体中文) • [العربية](#العربية)

---

## English

### Privacy Policy for Luminous Music Player

**Last Updated:** December 27, 2026

Luminous ("the Application") is designed as a local-first, privacy-focused audio player. I believe your music collection, listening habits, and personal metadata belong strictly to you.

---

#### 1. Information Collection & Use

Luminous does **not** collect or monetize personal data, usage analytics, tracking cookies, or telemetry. Information leaves your device only through the requests described in section 2.

* **Local Data**: All music library indices, playlists, equalizer presets, listening history, and application preferences are stored locally on your device in an isolated database.
* **No User Accounts**: Luminous does not require user registration or account creation. If you optionally choose to connect an external account (such as ListenBrainz or Last.fm), authentication credentials and tokens remain strictly on your device.

---

#### 2. Network Requests & External Services

Your local files play without an internet connection. Online features, including automatic update checks, are **on by default**. Switching Luminous to **Offline** in Settings › Integrations stops its requests to third-party internet services; your own WebDAV and Subsonic servers keep working.

Any service that receives a request can see your IP address. A request carries what is needed to answer it (such as an artist, album or song name) and usually the name and version of the app.

1. **Artwork and metadata**: Apple's iTunes Search API, MusicBrainz, fanart.tv, Deezer and Wikimedia Commons.
2. **Lyrics**: LRCLIB, NetEase Cloud Music (music.163.com) and Lyrics.ovh.
3. **Artist and album information**: MusicBrainz, Wikidata, Wikipedia, CritiqueBrainz and ListenBrainz, for biographies, reviews, concerts, new releases and similar artists.
4. **Internet radio and web streams**: The Radio Browser directory, which you choose whether to download and which is told when you play one of its stations. Playing or testing a station or stream connects to its server, and station icons are loaded from the addresses the directory lists.
5. **Accounts you connect (optional)**: ListenBrainz and Last.fm, through their official APIs. Scrobbling sends them the songs you play. If you turn on Discord Rich Presence, Luminous passes the current song to the Discord app on your computer, which shows it on your profile. Your credentials and tokens stay on your device.
6. **Updates**: The Microsoft Store, Flatpak, .deb and .rpm versions are updated by their store or package manager; other versions check GitHub Releases automatically. After an update, Luminous fetches the release highlights from esoltys.dev, telling it the version and how the app was installed.
7. **Add-on themes (optional, Microsoft Store version only)**: If you buy or use an add-on theme, Luminous asks the Microsoft Store whether you own it. To unlock it, Luminous sends a token issued by Microsoft that proves your purchase to Luminous's key service (luminous-keys.esoltys.dev, hosted on Cloudflare), which returns the key for that add-on, and downloads the encrypted add-on from luminous-addons.esoltys.dev. The key service does not keep a record of these requests and no account is created. As with any web request, the hosting provider can see your IP address. The key is remembered on your device for up to 30 days, protected for your Windows user account, so the service is asked about once a month. Purchases and payment are handled entirely by Microsoft under its own terms and privacy statement. This version asks the Microsoft Store about add-ons each time it starts, even if you own none. While Offline it asks nothing, and an add-on unlocked within the last 30 days keeps working.
8. **Microsoft OneDrive Integration (optional)**: If you sign in with your personal Microsoft account and enable automatic library backups or library sync, Luminous requests access only to its own OneDrive app folder (`Files.ReadWrite.AppFolder`) and uploads compressed snapshots of your library database (`Apps/Luminous/backups/*.lbak`) or per-device library state logs (`Apps/Luminous Music Player/sync/<device-id>/`) directly to your OneDrive account. Library sync includes music source metadata (WebDAV/Subsonic server names, URLs, usernames, and remote paths; OneDrive source folder IDs and paths; and local watched folder paths as suggestions, which may contain your OS account name), but **never** passwords or authentication tokens. Data in the OneDrive app folder is not end-to-end encrypted by Luminous. Nothing passes through a Luminous server, and your authentication tokens remain in your operating system's credential store. If you add OneDrive folders as music sources, Luminous also requests read access to your files (`Files.Read`) to scan and play those folders. Backups never include saved passwords, API keys or sign-ins, which are normally kept in your operating system's credential store.
9. **Your own servers**: Luminous connects to the WebDAV and Subsonic servers you add, to sync and play your music and, for Subsonic, to report plays and ratings. These connections continue while Offline.
10. **Feedback form (optional)**: "Send feedback" opens a Google Form in your browser, with the Luminous version and your operating system filled in; you can change or clear them. Nothing is sent until you submit it. Google stores your answers and I read them. An email address is optional and is only used to reply to you.

I run no analytics, and I do not receive your library or listening history.

---

#### 3. Data Storage & Security

Because all application data is maintained locally on your operating system, securing your data is governed by your device's security and permissions settings. Uninstalling Luminous removes local application caches according to system standards.

---

#### 4. Contact & Support

If you have questions about this privacy policy or Luminous, please open an issue on GitHub:
* **Repository**: [github.com/esoltys/luminous](https://github.com/esoltys/luminous)
* **Author**: Eric James Soltys

---

## Français

### Politique de confidentialité pour Luminous Music Player

**Dernière mise à jour :** 27 décembre 2026

Luminous (« l'Application ») est conçu comme un lecteur audio local et axé sur le respect de la vie privée. J'estime que votre collection musicale, vos habitudes d'écoute et vos métadonnées personnelles vous appartiennent exclusivement.

---

#### 1. Collecte et utilisation des renseignements

Luminous ne collecte et ne monétise **aucune** donnée personnelle, analyse d'utilisation, témoin de suivi (cookie) ou télémétrie. Des informations ne quittent votre appareil que par les requêtes décrites à la section 2.

* **Données locales** : Tous les index de bibliothèque musicale, listes de lecture, préréglages d'égaliseur, historiques d'écoute et préférences de l'application sont stockés localement sur votre appareil dans une base de données isolée.
* **Aucun compte utilisateur** : Luminous n'exige aucune inscription ni création de compte. Si vous choisissez de connecter un compte externe (tel que ListenBrainz ou Last.fm), les identifiants d'authentification et les jetons demeurent strictement sur votre appareil.

---

#### 2. Requêtes réseau et services externes

Vos fichiers locaux se lisent sans connexion Internet. Les fonctions en ligne, dont la recherche automatique de mises à jour, sont **activées par défaut**. Mettre Luminous **hors ligne** dans Paramètres › Intégrations arrête ses requêtes vers les services Internet tiers; vos propres serveurs WebDAV et Subsonic continuent de fonctionner.

Tout service qui reçoit une requête peut voir votre adresse IP. Une requête contient ce qu'il faut pour y répondre (par exemple le nom d'un artiste, d'un album ou d'une chanson) et généralement le nom et la version de l'application.

1. **Pochettes et métadonnées** : l'API de recherche iTunes d'Apple, MusicBrainz, fanart.tv, Deezer et Wikimedia Commons.
2. **Paroles** : LRCLIB, NetEase Cloud Music (music.163.com) et Lyrics.ovh.
3. **Renseignements sur les artistes et les albums** : MusicBrainz, Wikidata, Wikipédia, CritiqueBrainz et ListenBrainz, pour les biographies, les critiques, les concerts, les nouveautés et les artistes similaires.
4. **Radio Internet et flux Web** : le répertoire Radio Browser, que vous choisissez ou non de télécharger et qui est informé lorsque vous écoutez l'une de ses stations. Écouter ou tester une station ou un flux établit une connexion avec son serveur, et les icônes des stations sont chargées depuis les adresses inscrites au répertoire.
5. **Comptes que vous connectez (facultatif)** : ListenBrainz et Last.fm, par leurs API officielles. Le scrobbling leur envoie les chansons que vous écoutez. Si vous activez Discord Rich Presence, Luminous transmet la chanson en cours à l'application Discord sur votre ordinateur, qui l'affiche sur votre profil. Vos identifiants et jetons restent sur votre appareil.
6. **Mises à jour** : les versions Microsoft Store, Flatpak, .deb et .rpm sont mises à jour par leur boutique ou leur gestionnaire de paquets; les autres interrogent automatiquement GitHub Releases. Après une mise à jour, Luminous récupère les nouveautés de la version sur esoltys.dev, en lui indiquant la version et le mode d'installation.
7. **Thèmes additionnels (facultatif, version Microsoft Store seulement)** : Si vous achetez ou utilisez un thème additionnel, Luminous demande au Microsoft Store si vous le possédez. Pour le déverrouiller, Luminous transmet un jeton émis par Microsoft qui prouve votre achat au service de clés de Luminous (luminous-keys.esoltys.dev, hébergé chez Cloudflare), qui renvoie la clé de ce thème, puis télécharge le thème chiffré depuis luminous-addons.esoltys.dev. Le service de clés ne conserve aucun enregistrement de ces requêtes et aucun compte n'est créé. Comme pour toute requête Web, le fournisseur d'hébergement peut voir votre adresse IP. La clé est conservée sur votre appareil pendant 30 jours au plus, protégée pour votre compte Windows, de sorte que le service est sollicité environ une fois par mois. Les achats et le paiement sont entièrement gérés par Microsoft selon ses propres conditions et sa déclaration de confidentialité. Cette version interroge le Microsoft Store au sujet des thèmes additionnels à chaque démarrage, même si vous n'en possédez aucun. Hors ligne, elle ne demande rien, et un thème déverrouillé au cours des 30 derniers jours continue de fonctionner.
8. **Intégration Microsoft OneDrive (facultatif)** : Si vous vous connectez avec votre compte Microsoft personnel et activez les sauvegardes automatiques ou la synchronisation de la bibliothèque, Luminous demande l'accès à son seul dossier d'application OneDrive (`Files.ReadWrite.AppFolder`) et téléverse directement dans votre compte OneDrive des instantanés compressés de la base de données de votre bibliothèque (`Apps/Luminous/backups/*.lbak`) ou des journaux d'état par appareil (`Apps/Luminous Music Player/sync/<device-id>/`). La synchronisation comprend les métadonnées des sources de musique (noms, URL, noms d'utilisateur et chemins distants des serveurs WebDAV/Subsonic; identifiants et chemins des dossiers sources OneDrive; et chemins des dossiers locaux surveillés, à titre de suggestions, qui peuvent contenir le nom de votre compte du système d'exploitation), mais **jamais** de mots de passe ni de jetons d'authentification. Les données du dossier d'application OneDrive ne sont pas chiffrées de bout en bout par Luminous. Rien ne passe par un serveur de Luminous, et vos jetons d'authentification restent dans le gestionnaire d'identifiants de votre système d'exploitation. Si vous ajoutez des dossiers OneDrive comme sources de musique, Luminous demande aussi un accès en lecture à vos fichiers (`Files.Read`) pour analyser et lire ces dossiers. Les sauvegardes ne contiennent jamais les mots de passe, clés API ou connexions enregistrés, normalement conservés dans le gestionnaire d'identifiants de votre système.
9. **Vos propres serveurs** : Luminous se connecte aux serveurs WebDAV et Subsonic que vous ajoutez, pour synchroniser et lire votre musique et, pour Subsonic, signaler les écoutes et les évaluations. Ces connexions se poursuivent hors ligne.
10. **Formulaire de commentaires (facultatif)** : « Envoyer des commentaires » ouvre un formulaire Google dans votre navigateur, avec la version de Luminous et votre système d'exploitation déjà remplis; vous pouvez les modifier ou les effacer. Rien n'est envoyé avant que vous le soumettiez. Google conserve vos réponses et je les lis. L'adresse courriel est facultative et ne sert qu'à vous répondre.

Je n'utilise aucun outil d'analyse, et je ne reçois ni votre bibliothèque ni votre historique d'écoute.

---

#### 3. Stockage et sécurité des données

Comme toutes les données de l'application sont conservées localement sur votre système d'exploitation, la sécurité de vos données est régie par les paramètres de sécurité et d'autorisations de votre appareil. La désinstallation de Luminous supprime les caches locaux de l'application conformément aux normes du système.

---

#### 4. Contact et assistance

Si vous avez des questions concernant cette politique de confidentialité ou Luminous, veuillez ouvrir un ticket sur GitHub :
* **Dépôt** : [github.com/esoltys/luminous](https://github.com/esoltys/luminous)
* **Auteur** : Eric James Soltys

---

## Deutsch

### Datenschutzerklärung für Luminous Music Player

**Zuletzt aktualisiert:** 27. Dezember 2026

Luminous („die Anwendung“) ist als lokal arbeitender, auf den Schutz der Privatsphäre ausgerichteter Audioplayer konzipiert. Ich bin der Überzeugung, dass Ihre Musiksammlung, Ihre Hörgewohnheiten und Ihre persönlichen Metadaten ausschließlich Ihnen gehören.

---

#### 1. Erhebung und Verwendung von Informationen

Luminous erhebt oder vermarktet **keine** personenbezogenen Daten, Nutzungsanalysen, Tracking-Cookies oder Telemetriedaten. Informationen verlassen Ihr Gerät nur durch die in Abschnitt 2 beschriebenen Anfragen.

* **Lokale Daten**: Alle Mediathek-Indizes, Wiedergabelisten, Equalizer-Voreinstellungen, der Hörverlauf und die Anwendungseinstellungen werden lokal auf Ihrem Gerät in einer isolierten Datenbank gespeichert.
* **Keine Benutzerkonten**: Luminous erfordert keine Registrierung und kein Benutzerkonto. Wenn Sie optional ein externes Konto (etwa bei ListenBrainz oder Last.fm) verbinden, bleiben Anmeldedaten und Token ausschließlich auf Ihrem Gerät.

---

#### 2. Netzwerkanfragen und externe Dienste

Ihre lokalen Dateien werden ohne Internetverbindung abgespielt. Online-Funktionen einschließlich der automatischen Update-Prüfung sind **standardmäßig aktiviert**. Wenn Sie Luminous unter Einstellungen › Integrationen auf **Offline** stellen, enden die Anfragen an Internetdienste Dritter; Ihre eigenen WebDAV- und Subsonic-Server funktionieren weiterhin.

Jeder Dienst, der eine Anfrage erhält, kann Ihre IP-Adresse sehen. Eine Anfrage enthält, was zu ihrer Beantwortung nötig ist (etwa den Namen eines Interpreten, Albums oder Titels), und in der Regel Name und Version der Anwendung.

1. **Cover und Metadaten**: die iTunes Search API von Apple, MusicBrainz, fanart.tv, Deezer und Wikimedia Commons.
2. **Songtexte**: LRCLIB, NetEase Cloud Music (music.163.com) und Lyrics.ovh.
3. **Informationen zu Interpreten und Alben**: MusicBrainz, Wikidata, Wikipedia, CritiqueBrainz und ListenBrainz, für Biografien, Rezensionen, Konzerte, Neuerscheinungen und ähnliche Interpreten.
4. **Internetradio und Web-Streams**: das Verzeichnis Radio Browser, dessen Herunterladen Sie selbst wählen und dem mitgeteilt wird, wenn Sie einen seiner Sender abspielen. Das Abspielen oder Testen eines Senders oder Streams stellt eine Verbindung zu dessen Server her, und Sendersymbole werden von den im Verzeichnis genannten Adressen geladen.
5. **Verbundene Konten (optional)**: ListenBrainz und Last.fm über deren offizielle APIs. Beim Scrobbling werden die von Ihnen gehörten Titel übermittelt. Wenn Sie Discord Rich Presence aktivieren, gibt Luminous den laufenden Titel an die Discord-App auf Ihrem Computer weiter, die ihn in Ihrem Profil anzeigt. Ihre Anmeldedaten und Token bleiben auf Ihrem Gerät.
6. **Updates**: Die Versionen aus dem Microsoft Store sowie als Flatpak, .deb und .rpm werden über ihren Store oder Paketmanager aktualisiert; alle anderen prüfen automatisch GitHub Releases. Nach einem Update ruft Luminous die Neuerungen von esoltys.dev ab und übermittelt dabei die Version und die Art der Installation.
7. **Add-on-Designs (optional, nur Microsoft-Store-Version)**: Wenn Sie ein Add-on-Design kaufen oder verwenden, fragt Luminous den Microsoft Store, ob Sie es besitzen. Zum Freischalten sendet Luminous ein von Microsoft ausgestelltes Token, das Ihren Kauf belegt, an den Schlüsseldienst von Luminous (luminous-keys.esoltys.dev, gehostet bei Cloudflare), der den Schlüssel für dieses Add-on zurückgibt, und lädt das verschlüsselte Add-on von luminous-addons.esoltys.dev herunter. Der Schlüsseldienst führt keine Aufzeichnungen über diese Anfragen, und es wird kein Konto erstellt. Wie bei jeder Webanfrage kann der Hosting-Anbieter Ihre IP-Adresse sehen. Der Schlüssel wird bis zu 30 Tage lang auf Ihrem Gerät gespeichert und für Ihr Windows-Benutzerkonto geschützt, sodass der Dienst etwa einmal im Monat angefragt wird. Käufe und Zahlungen werden vollständig von Microsoft nach dessen eigenen Bedingungen und Datenschutzbestimmungen abgewickelt. Diese Version fragt den Microsoft Store bei jedem Start nach den Add-ons, auch wenn Sie keines besitzen. Offline wird nichts angefragt, und ein in den letzten 30 Tagen freigeschaltetes Add-on funktioniert weiterhin.
8. **Microsoft-OneDrive-Integration (optional)**: Wenn Sie sich mit Ihrem persönlichen Microsoft-Konto anmelden und automatische Sicherungen oder die Synchronisierung der Mediathek aktivieren, fordert Luminous nur Zugriff auf seinen eigenen OneDrive-App-Ordner an (`Files.ReadWrite.AppFolder`) und lädt komprimierte Abbilder Ihrer Mediathek-Datenbank (`Apps/Luminous/backups/*.lbak`) oder Statusprotokolle je Gerät (`Apps/Luminous Music Player/sync/<device-id>/`) direkt in Ihr OneDrive-Konto hoch. Die Synchronisierung enthält Metadaten der Musikquellen (Namen, URLs, Benutzernamen und entfernte Pfade von WebDAV-/Subsonic-Servern; IDs und Pfade von OneDrive-Quellordnern; sowie Pfade lokal überwachter Ordner als Vorschläge, die den Namen Ihres Betriebssystemkontos enthalten können), jedoch **niemals** Passwörter oder Anmeldetoken. Daten im OneDrive-App-Ordner werden von Luminous nicht Ende-zu-Ende verschlüsselt. Nichts läuft über einen Luminous-Server, und Ihre Anmeldetoken bleiben im Anmeldeinformationsspeicher Ihres Betriebssystems. Wenn Sie OneDrive-Ordner als Musikquellen hinzufügen, fordert Luminous zusätzlich Lesezugriff auf Ihre Dateien an (`Files.Read`), um diese Ordner zu durchsuchen und abzuspielen. Sicherungen enthalten niemals gespeicherte Passwörter, API-Schlüssel oder Anmeldungen; diese liegen normalerweise in der Anmeldeinformationsverwaltung deines Betriebssystems.
9. **Ihre eigenen Server**: Luminous verbindet sich mit den von Ihnen hinzugefügten WebDAV- und Subsonic-Servern, um Ihre Musik zu synchronisieren und abzuspielen und, bei Subsonic, Wiedergaben und Bewertungen zu melden. Diese Verbindungen bestehen auch offline.
10. **Feedback-Formular (optional)**: „Feedback senden“ öffnet ein Google-Formular in Ihrem Browser, in dem die Luminous-Version und Ihr Betriebssystem bereits eingetragen sind; Sie können beides ändern oder löschen. Gesendet wird erst, wenn Sie das Formular abschicken. Google speichert Ihre Antworten, und ich lese sie. Die E-Mail-Adresse ist freiwillig und wird nur verwendet, um Ihnen zu antworten.

Ich betreibe keine Analyse und erhalte weder Ihre Mediathek noch Ihren Hörverlauf.

---

#### 3. Datenspeicherung und Sicherheit

Da alle Anwendungsdaten lokal auf Ihrem Betriebssystem gehalten werden, richtet sich die Sicherheit Ihrer Daten nach den Sicherheits- und Berechtigungseinstellungen Ihres Geräts. Das Deinstallieren von Luminous entfernt die lokalen Zwischenspeicher der Anwendung gemäß den Systemstandards.

---

#### 4. Kontakt und Support

Bei Fragen zu dieser Datenschutzerklärung oder zu Luminous eröffnen Sie bitte ein Issue auf GitHub:
* **Repository**: [github.com/esoltys/luminous](https://github.com/esoltys/luminous)
* **Autor**: Eric James Soltys

---

## Español

### Política de privacidad de Luminous Music Player

**Última actualización:** 27 de diciembre de 2026

Luminous («la Aplicación») está diseñado como un reproductor de audio local y centrado en la privacidad. Creo que su colección de música, sus hábitos de escucha y sus metadatos personales le pertenecen exclusivamente a usted.

---

#### 1. Recopilación y uso de la información

Luminous **no** recopila ni monetiza datos personales, análisis de uso, cookies de seguimiento ni telemetría. La información solo sale de su dispositivo mediante las solicitudes descritas en la sección 2.

* **Datos locales**: Todos los índices de la biblioteca, las listas de reproducción, los ajustes preestablecidos del ecualizador, el historial de reproducción y las preferencias de la aplicación se almacenan localmente en su dispositivo, en una base de datos aislada.
* **Sin cuentas de usuario**: Luminous no exige registro ni creación de cuenta. Si decide conectar una cuenta externa (como ListenBrainz o Last.fm), las credenciales de autenticación y los tokens permanecen únicamente en su dispositivo.

---

#### 2. Solicitudes de red y servicios externos

Sus archivos locales se reproducen sin conexión a Internet. Las funciones en línea, incluida la búsqueda automática de actualizaciones, están **activadas de forma predeterminada**. Al poner Luminous **sin conexión** en Configuración › Integraciones se detienen sus solicitudes a servicios de Internet de terceros; sus propios servidores WebDAV y Subsonic siguen funcionando.

Todo servicio que recibe una solicitud puede ver su dirección IP. Una solicitud contiene lo necesario para responderla (como el nombre de un artista, álbum o canción) y, por lo general, el nombre y la versión de la aplicación.

1. **Carátulas y metadatos**: la API de búsqueda de iTunes de Apple, MusicBrainz, fanart.tv, Deezer y Wikimedia Commons.
2. **Letras**: LRCLIB, NetEase Cloud Music (music.163.com) y Lyrics.ovh.
3. **Información de artistas y álbumes**: MusicBrainz, Wikidata, Wikipedia, CritiqueBrainz y ListenBrainz, para biografías, reseñas, conciertos, novedades y artistas similares.
4. **Radio por Internet y transmisiones web**: el directorio Radio Browser, que usted decide si descargar y al que se informa cuando reproduce una de sus emisoras. Reproducir o probar una emisora o transmisión establece una conexión con su servidor, y los iconos de las emisoras se cargan desde las direcciones que figuran en el directorio.
5. **Cuentas que usted conecta (opcional)**: ListenBrainz y Last.fm, mediante sus API oficiales. El scrobbling les envía las canciones que escucha. Si activa Discord Rich Presence, Luminous pasa la canción actual a la aplicación de Discord de su equipo, que la muestra en su perfil. Sus credenciales y tokens permanecen en su dispositivo.
6. **Actualizaciones**: las versiones de Microsoft Store, Flatpak, .deb y .rpm se actualizan mediante su tienda o gestor de paquetes; las demás consultan GitHub Releases automáticamente. Tras una actualización, Luminous obtiene las novedades de la versión desde esoltys.dev, indicando la versión y cómo se instaló la aplicación.
7. **Temas complementarios (opcional, solo en la versión de Microsoft Store)**: Si compra o usa un tema complementario, Luminous pregunta a Microsoft Store si usted lo posee. Para desbloquearlo, Luminous envía un token emitido por Microsoft que acredita su compra al servicio de claves de Luminous (luminous-keys.esoltys.dev, alojado en Cloudflare), que devuelve la clave de ese complemento, y descarga el complemento cifrado desde luminous-addons.esoltys.dev. El servicio de claves no conserva ningún registro de estas solicitudes y no se crea ninguna cuenta. Como en cualquier solicitud web, el proveedor de alojamiento puede ver su dirección IP. La clave se conserva en su dispositivo hasta 30 días, protegida para su cuenta de usuario de Windows, por lo que se consulta al servicio aproximadamente una vez al mes. Las compras y los pagos los gestiona íntegramente Microsoft conforme a sus propias condiciones y su declaración de privacidad. Esta versión consulta a Microsoft Store sobre los complementos cada vez que se inicia, aunque usted no tenga ninguno. Sin conexión no consulta nada, y un complemento desbloqueado en los últimos 30 días sigue funcionando.
8. **Integración con Microsoft OneDrive (opcional)**: Si inicia sesión con su cuenta personal de Microsoft y activa las copias de seguridad automáticas o la sincronización de la biblioteca, Luminous solicita acceso únicamente a su propia carpeta de aplicación de OneDrive (`Files.ReadWrite.AppFolder`) y sube directamente a su cuenta de OneDrive copias comprimidas de la base de datos de su biblioteca (`Apps/Luminous/backups/*.lbak`) o registros de estado por dispositivo (`Apps/Luminous Music Player/sync/<device-id>/`). La sincronización incluye metadatos de las fuentes de música (nombres, URL, nombres de usuario y rutas remotas de servidores WebDAV/Subsonic; identificadores y rutas de las carpetas de origen de OneDrive; y rutas de carpetas locales vigiladas como sugerencias, que pueden contener el nombre de su cuenta del sistema operativo), pero **nunca** contraseñas ni tokens de autenticación. Luminous no cifra de extremo a extremo los datos de la carpeta de aplicación de OneDrive. Nada pasa por un servidor de Luminous, y sus tokens de autenticación permanecen en el almacén de credenciales de su sistema operativo. Si añade carpetas de OneDrive como fuentes de música, Luminous solicita además acceso de lectura a sus archivos (`Files.Read`) para analizar y reproducir esas carpetas. Las copias de seguridad nunca incluyen contraseñas, claves de API ni sesiones guardadas, que normalmente se conservan en el almacén de credenciales del sistema operativo.
9. **Sus propios servidores**: Luminous se conecta a los servidores WebDAV y Subsonic que usted añade para sincronizar y reproducir su música y, en el caso de Subsonic, comunicar reproducciones y valoraciones. Estas conexiones continúan sin conexión.
10. **Formulario de comentarios (opcional)**: «Enviar comentarios» abre un formulario de Google en su navegador, con la versión de Luminous y su sistema operativo ya rellenados; puede cambiarlos o borrarlos. No se envía nada hasta que usted lo envíe. Google almacena sus respuestas y yo las leo. La dirección de correo es opcional y solo se usa para responderle.

No utilizo herramientas de análisis y no recibo su biblioteca ni su historial de reproducción.

---

#### 3. Almacenamiento y seguridad de los datos

Como todos los datos de la aplicación se mantienen localmente en su sistema operativo, la seguridad de sus datos depende de la configuración de seguridad y de permisos de su dispositivo. Al desinstalar Luminous se eliminan los cachés locales de la aplicación conforme a los estándares del sistema.

---

#### 4. Contacto y asistencia

Si tiene preguntas sobre esta política de privacidad o sobre Luminous, abra una incidencia (issue) en GitHub:
* **Repositorio**: [github.com/esoltys/luminous](https://github.com/esoltys/luminous)
* **Autor**: Eric James Soltys

---

## Italiano

### Informativa sulla privacy di Luminous Music Player

**Ultimo aggiornamento:** 27 dicembre 2026

Luminous («l'Applicazione») è progettato come un lettore audio locale e attento alla privacy. Ritengo che la collezione musicale, le abitudini di ascolto e i metadati personali appartengano esclusivamente all'utente.

---

#### 1. Raccolta e uso delle informazioni

Luminous **non** raccoglie né monetizza dati personali, analisi di utilizzo, cookie di tracciamento o telemetria. Le informazioni lasciano il dispositivo solo tramite le richieste descritte nella sezione 2.

* **Dati locali**: Tutti gli indici della libreria, le playlist, i preset dell'equalizzatore, la cronologia di ascolto e le preferenze dell'applicazione sono archiviati localmente sul dispositivo dell'utente in un database isolato.
* **Nessun account utente**: Luminous non richiede registrazione né creazione di un account. Se l'utente sceglie di collegare un account esterno (come ListenBrainz o Last.fm), le credenziali di autenticazione e i token restano esclusivamente sul dispositivo.

---

#### 2. Richieste di rete e servizi esterni

I file locali si riproducono senza connessione a Internet. Le funzioni online, compreso il controllo automatico degli aggiornamenti, sono **attive per impostazione predefinita**. Impostando Luminous su **Offline** in Impostazioni › Integrazioni si interrompono le richieste verso servizi Internet di terze parti; i propri server WebDAV e Subsonic continuano a funzionare.

Ogni servizio che riceve una richiesta può vedere l'indirizzo IP. Una richiesta contiene ciò che serve per rispondere (per esempio il nome di un artista, di un album o di un brano) e di solito il nome e la versione dell'applicazione.

1. **Copertine e metadati**: l'API di ricerca iTunes di Apple, MusicBrainz, fanart.tv, Deezer e Wikimedia Commons.
2. **Testi**: LRCLIB, NetEase Cloud Music (music.163.com) e Lyrics.ovh.
3. **Informazioni su artisti e album**: MusicBrainz, Wikidata, Wikipedia, CritiqueBrainz e ListenBrainz, per biografie, recensioni, concerti, nuove uscite e artisti simili.
4. **Radio Internet e stream web**: la directory Radio Browser, che l'utente sceglie se scaricare e che viene informata quando si ascolta una delle sue stazioni. Riprodurre o provare una stazione o uno stream stabilisce una connessione con il relativo server, e le icone delle stazioni sono caricate dagli indirizzi elencati nella directory.
5. **Account collegati (facoltativi)**: ListenBrainz e Last.fm, tramite le loro API ufficiali. Lo scrobbling invia loro i brani ascoltati. Se si attiva Discord Rich Presence, Luminous passa il brano corrente all'app Discord sul computer, che lo mostra sul profilo. Le credenziali e i token restano sul dispositivo.
6. **Aggiornamenti**: le versioni Microsoft Store, Flatpak, .deb e .rpm sono aggiornate dal rispettivo store o gestore di pacchetti; le altre controllano automaticamente GitHub Releases. Dopo un aggiornamento, Luminous scarica le novità della versione da esoltys.dev, indicando la versione e il tipo di installazione.
7. **Temi aggiuntivi (facoltativi, solo versione Microsoft Store)**: Se l'utente acquista o usa un tema aggiuntivo, Luminous chiede al Microsoft Store se ne è in possesso. Per sbloccarlo, Luminous invia un token emesso da Microsoft che comprova l'acquisto al servizio di chiavi di Luminous (luminous-keys.esoltys.dev, ospitato su Cloudflare), che restituisce la chiave di quel componente, e scarica il componente cifrato da luminous-addons.esoltys.dev. Il servizio di chiavi non conserva alcuna registrazione di queste richieste e non viene creato alcun account. Come per qualsiasi richiesta web, il fornitore di hosting può vedere l'indirizzo IP. La chiave è conservata sul dispositivo per un massimo di 30 giorni, protetta per l'account utente di Windows, per cui il servizio viene interpellato circa una volta al mese. Acquisti e pagamenti sono gestiti interamente da Microsoft secondo i propri termini e la propria informativa sulla privacy. Questa versione interroga il Microsoft Store sui componenti aggiuntivi a ogni avvio, anche se non se ne possiede alcuno. Offline non chiede nulla, e un componente sbloccato negli ultimi 30 giorni continua a funzionare.
8. **Integrazione con Microsoft OneDrive (facoltativa)**: Se si accede con il proprio account Microsoft personale e si attivano i backup automatici o la sincronizzazione della libreria, Luminous richiede l'accesso solo alla propria cartella applicazione di OneDrive (`Files.ReadWrite.AppFolder`) e carica direttamente nell'account OneDrive istantanee compresse del database della libreria (`Apps/Luminous/backups/*.lbak`) o registri di stato per dispositivo (`Apps/Luminous Music Player/sync/<device-id>/`). La sincronizzazione include i metadati delle sorgenti musicali (nomi, URL, nomi utente e percorsi remoti dei server WebDAV/Subsonic; ID e percorsi delle cartelle sorgente di OneDrive; e percorsi delle cartelle locali monitorate come suggerimenti, che possono contenere il nome dell'account del sistema operativo), ma **mai** password o token di autenticazione. Luminous non cifra end-to-end i dati nella cartella applicazione di OneDrive. Nulla passa da un server di Luminous e i token di autenticazione restano nell'archivio credenziali del sistema operativo. Se si aggiungono cartelle di OneDrive come sorgenti musicali, Luminous richiede anche l'accesso in lettura ai file (`Files.Read`) per analizzare e riprodurre quelle cartelle. I backup non includono mai password, chiavi API o accessi salvati, che di norma sono conservati nell'archivio credenziali del sistema operativo.
9. **I propri server**: Luminous si collega ai server WebDAV e Subsonic aggiunti dall'utente per sincronizzare e riprodurre la musica e, per Subsonic, comunicare ascolti e valutazioni. Questi collegamenti continuano anche offline.
10. **Modulo di feedback (facoltativo)**: «Invia un feedback» apre un modulo Google nel browser, con la versione di Luminous e il sistema operativo già compilati; puoi modificarli o cancellarli. Non viene inviato nulla finché non lo invii tu. Google conserva le tue risposte e io le leggo. L'indirizzo e-mail è facoltativo e serve solo per risponderti.

Non uso strumenti di analisi e non ricevo né la libreria né la cronologia di ascolto.

---

#### 3. Archiviazione e sicurezza dei dati

Poiché tutti i dati dell'applicazione sono conservati localmente sul sistema operativo, la sicurezza dei dati dipende dalle impostazioni di sicurezza e di autorizzazione del dispositivo. La disinstallazione di Luminous rimuove le cache locali dell'applicazione secondo gli standard del sistema.

---

#### 4. Contatti e assistenza

Per domande su questa informativa sulla privacy o su Luminous è possibile aprire una issue su GitHub:
* **Repository**: [github.com/esoltys/luminous](https://github.com/esoltys/luminous)
* **Autore**: Eric James Soltys

---

## Русский

### Политика конфиденциальности Luminous Music Player

**Последнее обновление:** 27 декабря 2026 г.

Luminous («Приложение») разработан как локальный аудиопроигрыватель, ориентированный на защиту частной жизни. Я считаю, что ваша музыкальная коллекция, ваши привычки прослушивания и ваши личные метаданные принадлежат исключительно вам.

---

#### 1. Сбор и использование информации

Luminous **не** собирает и не монетизирует персональные данные, аналитику использования, файлы cookie для отслеживания и телеметрию. Информация покидает ваше устройство только через запросы, описанные в разделе 2.

* **Локальные данные**: Все индексы библиотеки, списки воспроизведения, пресеты эквалайзера, история прослушивания и настройки приложения хранятся локально на вашем устройстве в изолированной базе данных.
* **Без учётных записей**: Luminous не требует регистрации и создания учётной записи. Если вы по желанию подключаете внешнюю учётную запись (например, ListenBrainz или Last.fm), данные для входа и токены остаются исключительно на вашем устройстве.

---

#### 2. Сетевые запросы и внешние сервисы

Локальные файлы воспроизводятся без подключения к интернету. Онлайн-функции, включая автоматическую проверку обновлений, **включены по умолчанию**. Если перевести Luminous в режим **«Не в сети»** в разделе «Параметры › Интеграции», запросы к сторонним интернет-сервисам прекращаются; ваши собственные серверы WebDAV и Subsonic продолжают работать.

Любой сервис, получающий запрос, видит ваш IP-адрес. Запрос содержит то, что нужно для ответа (например, имя исполнителя, название альбома или песни), и обычно название и версию приложения.

1. **Обложки и метаданные**: iTunes Search API от Apple, MusicBrainz, fanart.tv, Deezer и Wikimedia Commons.
2. **Тексты песен**: LRCLIB, NetEase Cloud Music (music.163.com) и Lyrics.ovh.
3. **Сведения об исполнителях и альбомах**: MusicBrainz, Wikidata, Википедия, CritiqueBrainz и ListenBrainz: биографии, рецензии, концерты, новинки и похожие исполнители.
4. **Интернет-радио и веб-потоки**: каталог Radio Browser: вы сами решаете, загружать ли его, и ему сообщается, когда вы слушаете одну из его станций. При воспроизведении или проверке станции или потока устанавливается соединение с их сервером, а значки станций загружаются по адресам, указанным в каталоге.
5. **Подключаемые учётные записи (по желанию)**: ListenBrainz и Last.fm через их официальные API. При скробблинге им передаются прослушанные песни. Если включить Discord Rich Presence, Luminous передаёт текущую песню приложению Discord на вашем компьютере, а оно показывает её в вашем профиле. Данные для входа и токены остаются на вашем устройстве.
6. **Обновления**: версии из Microsoft Store, Flatpak, .deb и .rpm обновляются через свой магазин или менеджер пакетов; остальные автоматически проверяют GitHub Releases. После обновления Luminous загружает список новшеств с esoltys.dev, сообщая версию и способ установки.
7. **Темы-дополнения (необязательно, только версия из Microsoft Store)**: если вы покупаете или используете тему-дополнение, Luminous спрашивает у Microsoft Store, есть ли она у вас. Чтобы разблокировать её, Luminous отправляет выданный Microsoft токен, подтверждающий вашу покупку, в сервис ключей Luminous (luminous-keys.esoltys.dev, размещён в Cloudflare), который возвращает ключ для этого дополнения, и загружает зашифрованное дополнение с luminous-addons.esoltys.dev. Сервис ключей не ведёт учёта этих запросов, и учётная запись не создаётся. Как и при любом веб-запросе, хостинг-провайдер может видеть ваш IP-адрес. Ключ хранится на вашем устройстве не более 30 дней и защищён для вашей учётной записи Windows, поэтому обращение к сервису происходит примерно раз в месяц. Покупки и оплату полностью обрабатывает Microsoft в соответствии со своими условиями и заявлением о конфиденциальности. Эта версия спрашивает у Microsoft Store о дополнениях при каждом запуске, даже если у вас их нет. Не в сети она ничего не запрашивает, а дополнение, разблокированное за последние 30 дней, продолжает работать.
8. **Интеграция с Microsoft OneDrive (по желанию)**: Если вы входите с личной учётной записью Microsoft и включаете автоматическое резервное копирование или синхронизацию библиотеки, Luminous запрашивает доступ только к собственной папке приложения в OneDrive (`Files.ReadWrite.AppFolder`) и загружает сжатые снимки базы данных библиотеки (`Apps/Luminous/backups/*.lbak`) или журналы состояния по устройствам (`Apps/Luminous Music Player/sync/<device-id>/`) прямо в вашу учётную запись OneDrive. Синхронизация включает метаданные источников музыки (названия, URL, имена пользователей и удалённые пути серверов WebDAV/Subsonic; идентификаторы и пути исходных папок OneDrive; пути отслеживаемых локальных папок в качестве подсказок, которые могут содержать имя вашей учётной записи в операционной системе), но **никогда** не включает пароли и токены аутентификации. Luminous не применяет сквозное шифрование к данным в папке приложения OneDrive. Ничего не проходит через серверы Luminous, а токены аутентификации остаются в хранилище учётных данных вашей операционной системы. Если вы добавляете папки OneDrive как источники музыки, Luminous дополнительно запрашивает доступ на чтение ваших файлов (`Files.Read`), чтобы сканировать и воспроизводить эти папки. Сохранённые пароли, ключи API и данные входа никогда не попадают в резервные копии; обычно они хранятся в хранилище учётных данных операционной системы.
9. **Ваши собственные серверы**: Luminous подключается к добавленным вами серверам WebDAV и Subsonic, чтобы синхронизировать и воспроизводить музыку, а для Subsonic — сообщать о прослушиваниях и оценках. Эти соединения продолжаются и не в сети.
10. **Форма обратной связи (необязательно)**: «Отправить отзыв» открывает в браузере форму Google, в которой уже указаны версия Luminous и ваша операционная система; их можно изменить или удалить. Ничего не отправляется, пока вы сами не отправите форму. Google хранит ваши ответы, а я их читаю. Адрес электронной почты указывать необязательно, он нужен только для ответа вам.

Я не использую аналитику и не получаю ни вашу библиотеку, ни историю прослушивания.

---

#### 3. Хранение данных и безопасность

Поскольку все данные приложения хранятся локально в вашей операционной системе, безопасность ваших данных определяется настройками безопасности и разрешений вашего устройства. При удалении Luminous локальные кэши приложения удаляются в соответствии со стандартами системы.

---

#### 4. Контакты и поддержка

Если у вас есть вопросы об этой политике конфиденциальности или о Luminous, откройте обращение (issue) на GitHub:
* **Репозиторий**: [github.com/esoltys/luminous](https://github.com/esoltys/luminous)
* **Автор**: Eric James Soltys

---

## Українська

### Політика конфіденційності Luminous Music Player

**Останнє оновлення:** 27 грудня 2026 р.

Luminous («Застосунок») розроблено як локальний аудіоплеєр, зорієнтований на захист приватності. Я вважаю, що ваша музична колекція, ваші звички прослуховування та ваші особисті метадані належать виключно вам.

---

#### 1. Збирання та використання інформації

Luminous **не** збирає і не монетизує персональні дані, аналітику використання, файли cookie для стеження чи телеметрію. Інформація залишає ваш пристрій лише через запити, описані в розділі 2.

* **Локальні дані**: Усі індекси бібліотеки, списки відтворення, пресети еквалайзера, історія прослуховування та налаштування застосунку зберігаються локально на вашому пристрої в ізольованій базі даних.
* **Без облікових записів**: Luminous не вимагає реєстрації чи створення облікового запису. Якщо ви за бажанням підключаєте зовнішній обліковий запис (наприклад, ListenBrainz або Last.fm), дані для входу та токени залишаються виключно на вашому пристрої.

---

#### 2. Мережеві запити та зовнішні сервіси

Локальні файли відтворюються без підключення до інтернету. Онлайн-функції, зокрема автоматична перевірка оновлень, **увімкнені за замовчуванням**. Якщо перевести Luminous у режим **«Не в мережі»** в розділі «Налаштування › Інтеграції», запити до сторонніх інтернет-сервісів припиняються; ваші власні сервери WebDAV і Subsonic продовжують працювати.

Будь-який сервіс, що отримує запит, бачить вашу IP-адресу. Запит містить те, що потрібно для відповіді (наприклад, ім’я виконавця, назву альбому чи пісні), і зазвичай назву та версію застосунку.

1. **Обкладинки та метадані**: iTunes Search API від Apple, MusicBrainz, fanart.tv, Deezer і Wikimedia Commons.
2. **Тексти пісень**: LRCLIB, NetEase Cloud Music (music.163.com) і Lyrics.ovh.
3. **Відомості про виконавців та альбоми**: MusicBrainz, Wikidata, Вікіпедія, CritiqueBrainz і ListenBrainz: біографії, рецензії, концерти, новинки та схожі виконавці.
4. **Інтернет-радіо та вебпотоки**: каталог Radio Browser: ви самі вирішуєте, чи завантажувати його, і йому повідомляється, коли ви слухаєте одну з його станцій. Під час відтворення або перевірки станції чи потоку встановлюється з’єднання з їхнім сервером, а значки станцій завантажуються за адресами з каталогу.
5. **Облікові записи, які ви підключаєте (необов’язково)**: ListenBrainz і Last.fm через їхні офіційні API. Під час скроблінгу їм передаються прослухані пісні. Якщо ввімкнути Discord Rich Presence, Luminous передає поточну пісню застосунку Discord на вашому комп’ютері, а той показує її у вашому профілі. Дані для входу та токени залишаються на вашому пристрої.
6. **Оновлення**: версії з Microsoft Store, Flatpak, .deb і .rpm оновлюються через свій магазин або менеджер пакунків; інші автоматично перевіряють GitHub Releases. Після оновлення Luminous завантажує перелік новинок з esoltys.dev, повідомляючи версію та спосіб встановлення.
7. **Теми-доповнення (необов’язково, лише версія з Microsoft Store)**: якщо ви купуєте або використовуєте тему-доповнення, Luminous запитує в Microsoft Store, чи є вона у вас. Щоб розблокувати її, Luminous надсилає виданий Microsoft токен, що підтверджує вашу покупку, до сервісу ключів Luminous (luminous-keys.esoltys.dev, розміщений у Cloudflare), який повертає ключ для цього доповнення, і завантажує зашифроване доповнення з luminous-addons.esoltys.dev. Сервіс ключів не веде обліку цих запитів, і обліковий запис не створюється. Як і під час будь-якого вебзапиту, хостинг-провайдер може бачити вашу IP-адресу. Ключ зберігається на вашому пристрої не довше ніж 30 днів і захищений для вашого облікового запису Windows, тож звернення до сервісу відбувається приблизно раз на місяць. Покупки та оплату повністю обробляє Microsoft відповідно до власних умов і заяви про конфіденційність. Ця версія запитує в Microsoft Store про доповнення під час кожного запуску, навіть якщо їх у вас немає. Не в мережі вона нічого не запитує, а доповнення, розблоковане за останні 30 днів, продовжує працювати.
8. **Інтеграція з Microsoft OneDrive (необов’язково)**: Якщо ви входите з особистим обліковим записом Microsoft і вмикаєте автоматичне резервне копіювання або синхронізацію бібліотеки, Luminous запитує доступ лише до власної папки застосунку в OneDrive (`Files.ReadWrite.AppFolder`) і завантажує стиснуті знімки бази даних бібліотеки (`Apps/Luminous/backups/*.lbak`) або журнали стану за пристроями (`Apps/Luminous Music Player/sync/<device-id>/`) безпосередньо у ваш обліковий запис OneDrive. Синхронізація містить метадані джерел музики (назви, URL, імена користувачів і віддалені шляхи серверів WebDAV/Subsonic; ідентифікатори та шляхи папок-джерел OneDrive; шляхи відстежуваних локальних папок як підказки, які можуть містити назву вашого облікового запису в операційній системі), але **ніколи** не містить паролів і токенів автентифікації. Luminous не застосовує наскрізне шифрування до даних у папці застосунку OneDrive. Нічого не проходить через сервери Luminous, а токени автентифікації залишаються у сховищі облікових даних вашої операційної системи. Якщо ви додаєте папки OneDrive як джерела музики, Luminous додатково запитує доступ на читання ваших файлів (`Files.Read`), щоб сканувати й відтворювати ці папки. Збережені паролі, ключі API та дані входу ніколи не потрапляють до резервних копій; зазвичай вони зберігаються в сховищі облікових даних операційної системи.
9. **Ваші власні сервери**: Luminous підключається до доданих вами серверів WebDAV і Subsonic, щоб синхронізувати та відтворювати музику, а для Subsonic — повідомляти про прослуховування та оцінки. Ці з’єднання тривають і не в мережі.
10. **Форма зворотного зв'язку (необов'язково)**: «Надіслати відгук» відкриває у браузері форму Google, у якій уже вказано версію Luminous і вашу операційну систему; їх можна змінити або видалити. Нічого не надсилається, доки ви самі не надішлете форму. Google зберігає ваші відповіді, а я їх читаю. Адресу електронної пошти вказувати необов'язково, вона потрібна лише для відповіді вам.

Я не використовую аналітику і не отримую ні вашу бібліотеку, ні історію прослуховування.

---

#### 3. Зберігання даних і безпека

Оскільки всі дані застосунку зберігаються локально у вашій операційній системі, безпека ваших даних визначається налаштуваннями безпеки та дозволів вашого пристрою. Під час видалення Luminous локальні кеші застосунку видаляються відповідно до стандартів системи.

---

#### 4. Контакти та підтримка

Якщо у вас є запитання щодо цієї політики конфіденційності або Luminous, відкрийте запит (issue) на GitHub:
* **Репозиторій**: [github.com/esoltys/luminous](https://github.com/esoltys/luminous)
* **Автор**: Eric James Soltys

---

## Português

### Política de Privacidade do Luminous Music Player

**Última atualização:** 27 de dezembro de 2026

O Luminous ("o Aplicativo") foi projetado como um reprodutor de áudio local-first e focado em privacidade. Acredito que sua coleção de músicas, seus hábitos de escuta e seus metadados pessoais pertencem exclusivamente a você.

---

#### 1. Coleta e Uso de Informações

O Luminous **não** coleta nem monetiza dados pessoais, análises de uso, cookies de rastreamento ou telemetria. Informações só saem do seu dispositivo pelas solicitações descritas na seção 2.

* **Dados Locais**: Todos os índices da biblioteca de músicas, playlists, predefinições do equalizador, histórico de reprodução e preferências do aplicativo são armazenados localmente no seu dispositivo em um banco de dados isolado.
* **Sem Contas de Usuário**: O Luminous não exige cadastro nem criação de conta. Se você optar por conectar uma conta externa (como ListenBrainz ou Last.fm), suas credenciais de autenticação e tokens permanecerão exclusivamente no seu dispositivo.

---

#### 2. Solicitações de Rede e Serviços Externos

Seus arquivos locais tocam sem conexão com a internet. Os recursos on-line, incluindo a verificação automática de atualizações, vêm **ativados por padrão**. Colocar o Luminous **off-line** em Configurações › Integrações interrompe as solicitações a serviços de internet de terceiros; seus próprios servidores WebDAV e Subsonic continuam funcionando.

Todo serviço que recebe uma solicitação pode ver seu endereço IP. Uma solicitação leva o necessário para respondê-la (como o nome de um artista, álbum ou música) e geralmente o nome e a versão do aplicativo.

1. **Capas e metadados**: a iTunes Search API da Apple, MusicBrainz, fanart.tv, Deezer e Wikimedia Commons.
2. **Letras**: LRCLIB, NetEase Cloud Music (music.163.com) e Lyrics.ovh.
3. **Informações sobre artistas e álbuns**: MusicBrainz, Wikidata, Wikipédia, CritiqueBrainz e ListenBrainz, para biografias, resenhas, shows, lançamentos e artistas semelhantes.
4. **Rádio on-line e transmissões na web**: o diretório Radio Browser, que você escolhe se quer baixar e que é informado quando você toca uma de suas estações. Tocar ou testar uma estação ou transmissão conecta ao servidor dela, e os ícones das estações são carregados dos endereços listados no diretório.
5. **Contas que você conecta (opcional)**: ListenBrainz e Last.fm, por meio de suas APIs oficiais. O scrobbling envia a eles as músicas que você ouve. Se você ativar o Discord Rich Presence, o Luminous passa a música atual ao aplicativo Discord no seu computador, que a mostra no seu perfil. Suas credenciais e tokens permanecem no seu dispositivo.
6. **Atualizações**: as versões da Microsoft Store, Flatpak, .deb e .rpm são atualizadas pela loja ou pelo gerenciador de pacotes; as demais verificam o GitHub Releases automaticamente. Após uma atualização, o Luminous busca as novidades da versão em esoltys.dev, informando a versão e a forma de instalação.
7. **Temas complementares (opcional, apenas na versão da Microsoft Store)**: Se você comprar ou usar um tema complementar, o Luminous consulta a Microsoft Store para verificar se você o possui. Para desbloqueá-lo, o Luminous envia um token emitido pela Microsoft que comprova sua compra ao serviço de chaves do Luminous (luminous-keys.esoltys.dev, hospedado na Cloudflare), que retorna a chave daquele complemento e baixa o pacote criptografado de luminous-addons.esoltys.dev. O serviço de chaves não mantém registro dessas solicitações e nenhuma conta é criada. Como em qualquer solicitação na web, o provedor de hospedagem pode visualizar seu endereço IP. A chave é armazenada no seu dispositivo por até 30 dias, protegida para sua conta de usuário do Windows, de modo que o serviço é consultado aproximadamente uma vez por mês. Compras e pagamentos são processados integralmente pela Microsoft sob seus próprios termos e declaração de privacidade. Esta versão consulta a Microsoft Store sobre os complementos a cada inicialização, mesmo que você não tenha nenhum. Off-line ela não consulta nada, e um complemento desbloqueado nos últimos 30 dias continua funcionando.
8. **Integração com o Microsoft OneDrive (opcional)**: Se você entrar com sua conta pessoal da Microsoft e ativar os backups automáticos ou a sincronização da biblioteca, o Luminous solicita acesso apenas à própria pasta de aplicativo no OneDrive (`Files.ReadWrite.AppFolder`) e envia diretamente para sua conta do OneDrive cópias compactadas do banco de dados da biblioteca (`Apps/Luminous/backups/*.lbak`) ou registros de estado por dispositivo (`Apps/Luminous Music Player/sync/<device-id>/`). A sincronização inclui metadados das fontes de música (nomes, URLs, nomes de usuário e caminhos remotos de servidores WebDAV/Subsonic; IDs e caminhos das pastas de origem do OneDrive; e caminhos de pastas locais monitoradas como sugestões, que podem conter o nome da sua conta no sistema operacional), mas **nunca** senhas ou tokens de autenticação. O Luminous não criptografa de ponta a ponta os dados na pasta de aplicativo do OneDrive. Nada passa por um servidor do Luminous, e seus tokens de autenticação permanecem no repositório de credenciais do sistema operacional. Se você adicionar pastas do OneDrive como fontes de música, o Luminous também solicita acesso de leitura aos seus arquivos (`Files.Read`) para examinar e tocar essas pastas. Os backups nunca incluem senhas, chaves de API ou acessos salvos, que normalmente ficam no repositório de credenciais do sistema operacional.
9. **Seus próprios servidores**: O Luminous se conecta aos servidores WebDAV e Subsonic que você adiciona para sincronizar e tocar sua música e, no Subsonic, informar reproduções e avaliações. Essas conexões continuam off-line.
10. **Formulário de feedback (opcional)**: "Enviar feedback" abre um formulário do Google no seu navegador, com a versão do Luminous e o seu sistema operacional já preenchidos; você pode alterá-los ou apagá-los. Nada é enviado até que você o envie. O Google armazena suas respostas e eu as leio. O e-mail é opcional e só é usado para responder a você.

Não uso ferramentas de análise e não recebo sua biblioteca nem seu histórico de reprodução.

---

#### 3. Armazenamento e Segurança dos Dados

Como todos os dados do aplicativo são mantidos localmente no seu sistema operacional, a proteção dos seus dados é regida pelas configurações de segurança e permissões do seu dispositivo. A desinstalação do Luminous remove os caches locais do aplicativo de acordo com os padrões do sistema.

---

#### 4. Contato e Suporte

Se você tiver dúvidas sobre esta política de privacidade ou sobre o Luminous, abra uma issue no GitHub:
* **Repositório**: [github.com/esoltys/luminous](https://github.com/esoltys/luminous)
* **Autor**: Eric James Soltys

---

## हिन्दी

### Luminous Music Player के लिए गोपनीयता नीति

**अंतिम अद्यतन:** 27 दिसंबर 2026

Luminous ("एप्लिकेशन") को स्थानीय-प्रथम (local-first), गोपनीयता-केंद्रित ऑडियो प्लेयर के रूप में डिज़ाइन किया गया है। मेरा मानना है कि आपका संगीत संग्रह, सुनने की आदतें और व्यक्तिगत मेटाडेटा पूरी तरह केवल आपके हैं।

---

#### 1. जानकारी का संग्रह और उपयोग

Luminous कोई भी व्यक्तिगत डेटा, उपयोग विश्लेषण, ट्रैकिंग कुकीज़ या टेलीमेट्री एकत्र या मौद्रीकृत **नहीं** करता है। जानकारी आपके डिवाइस से केवल अनुभाग 2 में बताए गए अनुरोधों के ज़रिए बाहर जाती है।

* **स्थानीय डेटा**: सभी संगीत लाइब्रेरी अनुक्रमणिकाएँ, प्लेलिस्ट, इक्वलाइज़र प्रीसेट, सुनने का इतिहास और एप्लिकेशन प्राथमिकताएँ आपके डिवाइस पर एक पृथक डेटाबेस में स्थानीय रूप से संग्रहीत की जाती हैं।
* **कोई उपयोगकर्ता खाता नहीं**: Luminous को उपयोगकर्ता पंजीकरण या खाता बनाने की आवश्यकता नहीं है। यदि आप वैकल्पिक रूप से किसी बाहरी खाते (जैसे ListenBrainz या Last.fm) को कनेक्ट करना चुनते हैं, तो प्रमाणीकरण क्रेडेंशियल और टोकन पूरी तरह आपके डिवाइस पर रहते हैं।

---

#### 2. नेटवर्क अनुरोध और बाहरी सेवाएँ

आपकी स्थानीय फ़ाइलें इंटरनेट के बिना चलती हैं। स्वचालित अपडेट जाँच सहित ऑनलाइन सुविधाएँ **डिफ़ॉल्ट रूप से चालू** होती हैं। सेटिंग्स › एकीकरण में Luminous को **ऑफ़लाइन** करने पर तृतीय-पक्ष इंटरनेट सेवाओं को उसके अनुरोध रुक जाते हैं; आपके अपने WebDAV और Subsonic सर्वर काम करते रहते हैं।

जिस सेवा को अनुरोध मिलता है, वह आपका IP पता देख सकती है। अनुरोध में वही होता है जो उसका उत्तर देने के लिए चाहिए (जैसे कलाकार, एल्बम या गीत का नाम) और आम तौर पर एप्लिकेशन का नाम और संस्करण।

1. **कवर आर्ट और मेटाडेटा**: Apple का iTunes Search API, MusicBrainz, fanart.tv, Deezer और Wikimedia Commons।
2. **बोल**: LRCLIB, NetEase Cloud Music (music.163.com) और Lyrics.ovh।
3. **कलाकार और एल्बम की जानकारी**: जीवनियों, समीक्षाओं, कॉन्सर्ट, नई रिलीज़ और मिलते-जुलते कलाकारों के लिए MusicBrainz, Wikidata, Wikipedia, CritiqueBrainz और ListenBrainz।
4. **इंटरनेट रेडियो और वेब स्ट्रीम**: Radio Browser निर्देशिका, जिसे डाउनलोड करना है या नहीं यह आप तय करते हैं, और जब आप उसका कोई स्टेशन चलाते हैं तो उसे सूचित किया जाता है। कोई स्टेशन या स्ट्रीम चलाने या जाँचने पर उसके सर्वर से कनेक्शन होता है, और स्टेशन के आइकन निर्देशिका में दिए पतों से लोड होते हैं।
5. **आपके जोड़े गए खाते (वैकल्पिक)**: ListenBrainz और Last.fm, उनके आधिकारिक API के ज़रिए। स्क्रॉबलिंग में आपके सुने गीत उन्हें भेजे जाते हैं। Discord Rich Presence चालू करने पर Luminous मौजूदा गीत आपके कंप्यूटर के Discord ऐप को देता है, जो उसे आपकी प्रोफ़ाइल पर दिखाता है। आपके क्रेडेंशियल और टोकन आपके डिवाइस पर रहते हैं।
6. **अपडेट**: Microsoft Store, Flatpak, .deb और .rpm संस्करण अपने स्टोर या पैकेज मैनेजर से अपडेट होते हैं; बाकी संस्करण अपने-आप GitHub Releases जाँचते हैं। अपडेट के बाद Luminous esoltys.dev से रिलीज़ की मुख्य बातें लाता है, और संस्करण तथा इंस्टॉल का तरीका बताता है।
7. **ऐड-ऑन थीम (वैकल्पिक, केवल Microsoft Store संस्करण)**: यदि आप कोई ऐड-ऑन थीम खरीदते या उपयोग करते हैं, तो Luminous Microsoft Store से पूछता है कि क्या वह आपके पास है। इसे अनलॉक करने के लिए, Luminous Microsoft द्वारा जारी एक टोकन, जो आपकी खरीदारी को प्रमाणित करता है, Luminous की कुंजी सेवा (luminous-keys.esoltys.dev, Cloudflare पर होस्टेड) को भेजता है, जो उस ऐड-ऑन की कुंजी लौटाती है, और एन्क्रिप्टेड ऐड-ऑन को luminous-addons.esoltys.dev से डाउनलोड करता है। कुंजी सेवा इन अनुरोधों का कोई रिकॉर्ड नहीं रखती और कोई खाता नहीं बनाया जाता। किसी भी वेब अनुरोध की तरह, होस्टिंग प्रदाता आपका IP पता देख सकता है। यह कुंजी आपके डिवाइस पर 30 दिनों तक सहेजी जाती है, और आपके Windows उपयोगकर्ता खाते के लिए सुरक्षित रहती है, इसलिए सेवा से लगभग महीने में एक बार पूछा जाता है। खरीदारी और भुगतान पूरी तरह Microsoft द्वारा उसकी अपनी शर्तों और गोपनीयता कथन के अंतर्गत सँभाले जाते हैं। यह संस्करण हर बार शुरू होने पर Microsoft Store से ऐड-ऑन के बारे में पूछता है, भले ही आपके पास कोई न हो। ऑफ़लाइन रहते हुए यह कुछ नहीं पूछता, और पिछले 30 दिनों में अनलॉक किया गया ऐड-ऑन काम करता रहता है।
8. **Microsoft OneDrive एकीकरण (वैकल्पिक)**: यदि आप अपने निजी Microsoft खाते से साइन इन करके स्वचालित बैकअप या लाइब्रेरी सिंक चालू करते हैं, तो Luminous केवल अपने OneDrive ऐप फ़ोल्डर (`Files.ReadWrite.AppFolder`) की पहुँच माँगता है और आपकी लाइब्रेरी डेटाबेस के संपीड़ित स्नैपशॉट (`Apps/Luminous/backups/*.lbak`) या प्रति-डिवाइस स्थिति लॉग (`Apps/Luminous Music Player/sync/<device-id>/`) सीधे आपके OneDrive खाते में अपलोड करता है। लाइब्रेरी सिंक में संगीत स्रोतों का मेटाडेटा (WebDAV/Subsonic सर्वर के नाम, URL, उपयोगकर्ता नाम और रिमोट पथ; OneDrive स्रोत फ़ोल्डर के ID और पथ; तथा सुझाव के रूप में निगरानी वाले स्थानीय फ़ोल्डरों के पथ, जिनमें आपके ऑपरेटिंग सिस्टम खाते का नाम हो सकता है) शामिल होता है, पर पासवर्ड या प्रमाणीकरण टोकन **कभी नहीं**। OneDrive ऐप फ़ोल्डर के डेटा को Luminous एंड-टू-एंड एन्क्रिप्ट नहीं करता। कुछ भी Luminous सर्वर से होकर नहीं जाता, और आपके प्रमाणीकरण टोकन आपके ऑपरेटिंग सिस्टम के क्रेडेंशियल स्टोर में रहते हैं। यदि आप OneDrive फ़ोल्डरों को संगीत स्रोत के रूप में जोड़ते हैं, तो Luminous उन फ़ोल्डरों को स्कैन करने और चलाने के लिए आपकी फ़ाइलें पढ़ने की पहुँच (`Files.Read`) भी माँगता है। बैकअप में सहेजे गए पासवर्ड, API कुंजियाँ या साइन-इन कभी शामिल नहीं होते; ये सामान्यतः आपके ऑपरेटिंग सिस्टम के क्रेडेंशियल स्टोर में रहते हैं।
9. **आपके अपने सर्वर**: Luminous आपके जोड़े गए WebDAV और Subsonic सर्वरों से आपका संगीत सिंक करने और चलाने के लिए, और Subsonic में प्ले व रेटिंग भेजने के लिए जुड़ता है। ये कनेक्शन ऑफ़लाइन रहते हुए भी जारी रहते हैं।
10. **फ़ीडबैक फ़ॉर्म (वैकल्पिक)**: "फ़ीडबैक भेजें" आपके ब्राउज़र में एक Google फ़ॉर्म खोलता है, जिसमें Luminous का संस्करण और आपका ऑपरेटिंग सिस्टम पहले से भरा होता है; आप इन्हें बदल या मिटा सकते हैं। जब तक आप फ़ॉर्म जमा नहीं करते, कुछ भी नहीं भेजा जाता। Google आपके उत्तर संग्रहीत करता है और मैं उन्हें पढ़ता हूँ। ईमेल पता वैकल्पिक है और केवल आपको उत्तर देने के लिए उपयोग होता है।

मैं कोई विश्लेषण उपकरण नहीं चलाता, और मुझे आपकी लाइब्रेरी या सुनने का इतिहास नहीं मिलता।

---

#### 3. डेटा संग्रहण और सुरक्षा

चूँकि सभी एप्लिकेशन डेटा आपके ऑपरेटिंग सिस्टम पर स्थानीय रूप से रखा जाता है, इसलिए आपके डेटा की सुरक्षा आपके डिवाइस की सुरक्षा और अनुमति सेटिंग्स द्वारा नियंत्रित होती है। Luminous को अनइंस्टॉल करने पर सिस्टम मानकों के अनुसार स्थानीय एप्लिकेशन कैश हटा दिए जाते हैं।

---

#### 4. संपर्क और सहायता

यदि आपके पास इस गोपनीयता नीति या Luminous के बारे में कोई प्रश्न हैं, तो कृपया GitHub पर एक इश्यू खोलें:
* **रिपॉज़िटरी**: [github.com/esoltys/luminous](https://github.com/esoltys/luminous)
* **लेखक**: Eric James Soltys

---

## 简体中文

### Luminous Music Player 隐私政策

**最后更新日期：** 2026年12月27日

Luminous（以下简称“本应用”）旨在成为一款本地优先、注重隐私保护的音频播放器。我坚信，您的音乐收藏、聆听习惯以及个人元数据完全属于您自己。

---

#### 1. 信息收集与使用

Luminous **不会**收集或变现任何个人数据、使用情况分析、跟踪 Cookie 或遥测信息。信息仅会通过第 2 节所述的请求离开您的设备。

* **本地数据**：所有音乐媒体库索引、播放列表、均衡器预设、聆听历史和应用偏好设置均存储在您本地设备的独立数据库中。
* **无需用户账号**：Luminous 不要求用户注册或创建账号。如果您自愿选择连接外部账号（例如 ListenBrainz 或 Last.fm），身份验证凭据和令牌将严格保留在您的设备上。

---

#### 2. 网络请求与外部服务

本地文件无需网络连接即可播放。在线功能（包括自动检查更新）**默认开启**。在“设置 › 集成”中将 Luminous 设为**离线**后，它将停止向第三方互联网服务发送请求；您自己的 WebDAV 和 Subsonic 服务器仍可正常使用。

接收请求的任何服务都能看到您的 IP 地址。请求中包含回应所需的内容（例如艺术家、专辑或歌曲名称），通常还包含应用名称和版本号。

1. **封面与元数据**：Apple 的 iTunes Search API、MusicBrainz、fanart.tv、Deezer 和 Wikimedia Commons。
2. **歌词**：LRCLIB、网易云音乐（music.163.com）和 Lyrics.ovh。
3. **艺术家与专辑信息**：MusicBrainz、Wikidata、维基百科、CritiqueBrainz 和 ListenBrainz，用于简介、评论、演出、新发行和相似艺术家。
4. **网络电台与网络音频流**：Radio Browser 目录：是否下载由您决定；当您播放其中的电台时，它会收到通知。播放或测试电台或音频流时会连接其服务器，电台图标从目录列出的地址加载。
5. **您连接的账号（可选）**：通过官方 API 连接 ListenBrainz 和 Last.fm。Scrobble 会向它们发送您播放的歌曲。如果开启 Discord Rich Presence，Luminous 会将当前歌曲交给您电脑上的 Discord 应用，由其显示在您的个人资料中。您的凭据和令牌保留在您的设备上。
6. **更新**：Microsoft Store、Flatpak、.deb 和 .rpm 版本由各自的应用商店或软件包管理器更新；其他版本会自动检查 GitHub Releases。更新后，Luminous 会从 esoltys.dev 获取版本亮点，并告知版本号和安装方式。
7. **附加主题（可选，仅限 Microsoft Store 版本）**：如果您购买或使用附加主题，Luminous 会向 Microsoft Store 查询您是否拥有该主题。为解锁主题，Luminous 会将 Microsoft 签发的购买凭证令牌发送至 Luminous 的密钥服务（luminous-keys.esoltys.dev，托管于 Cloudflare），该服务会返回对应附加组件的密钥，随后从 luminous-addons.esoltys.dev 下载加密的附加组件包。密钥服务不会留存这些请求的记录，也不会创建任何账号。与所有网络请求一样，托管服务提供商可以看到您的 IP 地址。该密钥会在您的设备上保留最多 30 天，并受您的 Windows 用户账号保护，因此大约每月只需向服务验证一次。购买与付款流程完全由 Microsoft 依据其自身条款和隐私声明处理。此版本每次启动时都会向 Microsoft Store 查询附加组件，即使您没有任何附加组件。离线时不会查询，最近 30 天内解锁的附加组件仍可使用。
8. **Microsoft OneDrive 集成（可选）**：如果您使用个人 Microsoft 账号登录并开启自动备份或媒体库同步，Luminous 仅请求访问其自身的 OneDrive 应用文件夹（`Files.ReadWrite.AppFolder`），并将媒体库数据库的压缩快照（`Apps/Luminous/backups/*.lbak`）或各设备的状态日志（`Apps/Luminous Music Player/sync/<device-id>/`）直接上传到您的 OneDrive 账号。媒体库同步包含音乐来源元数据（WebDAV/Subsonic 服务器名称、URL、用户名和远程路径；OneDrive 来源文件夹 ID 和路径；以及作为建议的本地监视文件夹路径，其中可能包含您的操作系统账号名），但**绝不**包含密码或身份验证令牌。Luminous 不对 OneDrive 应用文件夹中的数据做端到端加密。任何内容都不经过 Luminous 服务器，您的身份验证令牌保存在操作系统的凭据存储中。如果您将 OneDrive 文件夹添加为音乐来源，Luminous 还会请求读取您文件的权限（`Files.Read`），以扫描和播放这些文件夹。备份绝不包含已保存的密码、API 密钥或登录信息，这些内容通常保存在操作系统的凭据存储中。
9. **您自己的服务器**：Luminous 会连接您添加的 WebDAV 和 Subsonic 服务器，以同步和播放音乐，并向 Subsonic 上报播放记录和评分。离线时这些连接仍会继续。
10. **反馈表单（可选）**：“发送反馈”会在浏览器中打开一个 Google 表单，其中已填好 Luminous 版本和您的操作系统，您可以修改或清除。在您提交之前不会发送任何内容。您的回答由 Google 存储，并由我阅读。电子邮件地址为选填项，仅用于回复您。

我不使用任何分析工具，也不会收到您的媒体库或聆听历史。

---

#### 3. 数据存储与安全

由于所有应用数据均在您的操作系统本地维护，您的数据安全受设备自身的安全与权限设置保护。卸载 Luminous 将按照系统标准移除本地应用缓存。

---

#### 4. 联系与支持

如果您对本隐私政策或 Luminous 有任何疑问，请在 GitHub 上提交 Issue：
* **代码仓库**：[github.com/esoltys/luminous](https://github.com/esoltys/luminous)
* **作者**：Eric James Soltys

---

## العربية

### سياسة الخصوصية لتطبيق Luminous Music Player

**آخر تحديث:** 27 ديسمبر 2026

صُمّم Luminous («التطبيق») ليكون مشغل صوتيات يعتمد على التخزين المحلي أولًا ويركّز على الخصوصية. وأنا أؤمن بأن مجموعتكم الموسيقية وعادات استماعكم وبياناتكم الوصفية الشخصية تخصّكم وحدكم.

---

#### 1. جمع المعلومات واستخدامها

لا يقوم Luminous **بجمع** أو استثمار أي بيانات شخصية أو تحليلات استخدام أو ملفات تعريف ارتباط للتتبع أو بيانات قياس استخدام (Telemetry). ولا تغادر المعلومات جهازكم إلا عبر الطلبات الموضحة في القسم 2.

* **البيانات المحلية**: تُخزَّن جميع فهارس مكتبة الموسيقى وقوائم التشغيل والإعدادات المسبقة لمعادل الصوت وسجل الاستماع وتفضيلات التطبيق محليًا على جهازكم في قاعدة بيانات معزولة.
* **عدم وجود حسابات مستخدمين**: لا يتطلب Luminous تسجيل مستخدم أو إنشاء حساب. وإذا اخترتم طوعًا ربط حساب خارجي (مثل ListenBrainz أو Last.fm)، تظل بيانات اعتماد المصادقة والرموز المميزة محفوظة على جهازكم حصرًا.

---

#### 2. طلبات الشبكة والخدمات الخارجية

تعمل ملفاتكم المحلية دون اتصال بالإنترنت. أما الميزات المتصلة، ومنها التحقق التلقائي من التحديثات، فهي **مفعّلة افتراضيًا**. وعند ضبط Luminous على **غير متصل** من الإعدادات › التكاملات تتوقف طلباته إلى خدمات الإنترنت التابعة لأطراف ثالثة، وتستمر خوادم WebDAV وSubsonic الخاصة بكم في العمل.

يمكن لأي خدمة تتلقى طلبًا أن ترى عنوان IP الخاص بكم. ويحمل الطلب ما يلزم للرد عليه (مثل اسم الفنان أو الألبوم أو الأغنية)، وعادةً اسم التطبيق وإصداره.

1. **صور الأغلفة والبيانات الوصفية**: واجهة iTunes Search API من Apple وMusicBrainz وfanart.tv وDeezer وWikimedia Commons.
2. **كلمات الأغاني**: LRCLIB وNetEase Cloud Music (music.163.com) وLyrics.ovh.
3. **معلومات الفنانين والألبومات**: MusicBrainz وWikidata وWikipedia وCritiqueBrainz وListenBrainz، للسير والمراجعات والحفلات والإصدارات الجديدة والفنانين المشابهين.
4. **راديو الإنترنت وبثّ الويب**: دليل Radio Browser، الذي تقررون أنتم تنزيله من عدمه، ويُبلَّغ عندما تشغّلون إحدى محطاته. ويؤدي تشغيل محطة أو بثّ أو اختباره إلى الاتصال بخادمه، وتُحمَّل أيقونات المحطات من العناوين المدرجة في الدليل.
5. **الحسابات التي تربطونها (اختيارية)**: ListenBrainz وLast.fm عبر واجهاتها الرسمية. ويرسل تسجيل الاستماع إليها الأغاني التي تشغّلونها. وإذا فعّلتم Discord Rich Presence فإن Luminous يمرّر الأغنية الحالية إلى تطبيق Discord على حاسوبكم، فيعرضها في ملفكم الشخصي. وتبقى بيانات اعتمادكم ورموزكم على جهازكم.
6. **التحديثات**: تُحدَّث إصدارات Microsoft Store وFlatpak و‎.deb و‎.rpm عبر متجرها أو مدير الحزم، وتتحقق الإصدارات الأخرى من GitHub Releases تلقائيًا. وبعد التحديث يجلب Luminous أبرز ما في الإصدار من esoltys.dev، مبلّغًا رقم الإصدار وطريقة التثبيت.
7. **سمات الإضافات (اختيارية، إصدار Microsoft Store فقط)**: إذا اشتريتم سمة إضافة أو استخدمتموها، يستعلم Luminous من Microsoft Store عمّا إذا كنتم تملكونها. ولفك قفلها، يرسل Luminous رمزًا صادرًا عن Microsoft يثبت شراءكم إلى خدمة مفاتيح Luminous (luminous-keys.esoltys.dev، المستضافة على Cloudflare)، والتي تُعيد مفتاح تلك الإضافة، ثم يُنزِّل الإضافة المشفرة من luminous-addons.esoltys.dev. لا تحتفظ خدمة المفاتيح بسجل لهذه الطلبات ولا يتم إنشاء أي حساب. وكما هو الحال مع أي طلب ويب، يمكن لمزود الاستضافة رؤية عنوان IP الخاص بكم. ويُحفَظ المفتاح على جهازكم لمدة تصل إلى 30 يومًا، محميًا لحساب مستخدم Windows الخاص بكم، بحيث لا يُستعلم من الخدمة إلا نحو مرة واحدة شهريًا. وتتولى Microsoft بالكامل عمليات الشراء والدفع وفق شروطها وبيان الخصوصية الخاص بها. يستعلم هذا الإصدار من Microsoft Store عن الإضافات في كل مرة يبدأ فيها، حتى لو لم تملكوا أيًّا منها. وفي وضع غير متصل لا يستعلم عن شيء، وتستمر في العمل أي إضافة فُكّ قفلها خلال آخر 30 يومًا.
8. **تكامل Microsoft OneDrive (اختياري)**: إذا سجّلتم الدخول بحساب Microsoft الشخصي وفعّلتم النسخ الاحتياطي التلقائي أو مزامنة المكتبة، يطلب Luminous الوصول إلى مجلد تطبيقه في OneDrive فقط (`Files.ReadWrite.AppFolder`)، ويرفع مباشرةً إلى حسابكم لقطات مضغوطة من قاعدة بيانات المكتبة (`Apps/Luminous/backups/*.lbak`) أو سجلات حالة لكل جهاز (`Apps/Luminous Music Player/sync/<device-id>/`). وتشمل المزامنة البيانات الوصفية لمصادر الموسيقى (أسماء خوادم WebDAV/Subsonic وعناوينها وأسماء المستخدمين والمسارات البعيدة؛ ومعرّفات مجلدات مصادر OneDrive ومساراتها؛ ومسارات المجلدات المحلية المراقبة على سبيل الاقتراح، وقد تحتوي على اسم حسابكم في نظام التشغيل)، لكنها لا تشمل **أبدًا** كلمات المرور أو رموز المصادقة. ولا يشفّر Luminous البيانات في مجلد تطبيق OneDrive تشفيرًا تامًّا بين الطرفين. ولا يمر أي شيء عبر خادم تابع لـ Luminous، وتبقى رموز المصادقة في مخزن بيانات الاعتماد في نظام التشغيل. وإذا أضفتم مجلدات من OneDrive كمصادر للموسيقى، يطلب Luminous أيضًا إذن قراءة ملفاتكم (`Files.Read`) لفحص تلك المجلدات وتشغيلها. لا تتضمن النسخ الاحتياطية أبدًا كلمات المرور أو مفاتيح API أو تسجيلات الدخول المحفوظة، إذ تُحفظ عادةً في مخزن بيانات الاعتماد بنظام التشغيل.
9. **خوادمكم الخاصة**: يتصل Luminous بخوادم WebDAV وSubsonic التي تضيفونها لمزامنة موسيقاكم وتشغيلها، وللإبلاغ عن مرات التشغيل والتقييمات في Subsonic. وتستمر هذه الاتصالات في وضع غير متصل.
10. **نموذج الملاحظات (اختياري)**: يفتح «إرسال ملاحظات» نموذج Google في متصفحك، وقد مُلئ فيه إصدار Luminous ونظام التشغيل لديك، ويمكنك تغييرهما أو مسحهما. لا يُرسل شيء قبل أن ترسل النموذج. تخزّن Google إجاباتك وأنا أقرؤها. البريد الإلكتروني اختياري ولا يُستخدم إلا للرد عليك.

لا أستخدم أي أدوات تحليل، ولا تصلني مكتبتكم ولا سجل استماعكم.

---

#### 3. تخزين البيانات وأمنها

نظرًا لأن جميع بيانات التطبيق تُحفَظ محليًا على نظام التشغيل لديكم، يخضع تأمين بياناتكم لإعدادات الأمان والأذونات الخاصة بجهازكم. وتؤدي إزالة تثبيت Luminous إلى إزالة ذاكرات التخزين المؤقت المحلية للتطبيق وفق معايير النظام.

---

#### 4. التواصل والدعم

إذا كانت لديكم أسئلة حول سياسة الخصوصية هذه أو حول Luminous، يرجى فتح مشكلة (issue) على GitHub:
* **المستودع**: [github.com/esoltys/luminous](https://github.com/esoltys/luminous)
* **المؤلف**: Eric James Soltys

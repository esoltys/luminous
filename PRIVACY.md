# Privacy Policy for Luminous Music Player / Politique de confidentialité / Datenschutzerklärung / Política de privacidad / Informativa sulla privacy / Политика конфиденциальности / Політика конфіденційності / Política de Privacidade / गोपनीयता नीति / 隐私政策 / سياسة الخصوصية

[English](#english) • [Français](#français) • [Deutsch](#deutsch) • [Español](#español) • [Italiano](#italiano) • [Русский](#русский) • [Українська](#українська) • [Português](#português) • [हिन्दी](#हिन्दी) • [简体中文](#简体中文) • [العربية](#العربية)

---

## English

### Privacy Policy for Luminous Music Player

**Last Updated:** October 5, 2026

Luminous ("the Application") is designed as a local-first, privacy-focused audio player. We believe your music collection, listening habits, and personal metadata belong strictly to you.

---

#### 1. Information Collection & Use

Luminous does **not** collect, store, transmit, or monetize any personal data, usage analytics, tracking cookies, or telemetry, apart from the optional add-on requests described in section 2.

* **Local Data**: All music library indices, playlists, equalizer presets, listening history, and application preferences are stored locally on your device in an isolated database.
* **No User Accounts**: Luminous does not require user registration or account creation. If you optionally choose to connect an external account (such as MusicBrainz or ListenBrainz), authentication credentials and tokens remain strictly on your device.

---

#### 2. Network Requests & External Services

Luminous operates offline by default. Optional network requests are made strictly to deliver user-requested features:

1. **Cover Art & Metadata Lookup**: If enabled, the application queries public web APIs (such as iTunes Search API and MusicBrainz) to retrieve album artwork or track metadata for your local files.
2. **Lyric Search**: When displaying song lyrics, the application fetches lyrics from public services (such as LRCLIB and Lyrics.ovh).
3. **Application Updates**: When checking for software updates, the application queries GitHub Releases to determine if a newer version of Luminous is available.
4. **MusicBrainz & ListenBrainz Integrations**: If you connect your MusicBrainz account or configure scrobbling, Luminous only uses this connection to communicate with official MusicBrainz and ListenBrainz APIs. Your credentials and tokens remain strictly on your device, and your personal data is never tracked, collected, or shared.

5. **Add-on themes (optional, Microsoft Store version only)**: If you buy or use an add-on theme, Luminous asks the Microsoft Store whether you own it. To unlock it, Luminous sends a token issued by Microsoft that proves your purchase to Luminous's key service (luminous-keys.esoltys.dev, hosted on Cloudflare), which returns the key for that add-on, and downloads the encrypted add-on from luminous-addons.esoltys.dev. The key service does not keep a record of these requests and no account is created. As with any web request, the hosting provider can see your IP address. The key is remembered on your device for up to 30 days, protected for your Windows user account, so the service is asked about once a month. Purchases and payment are handled entirely by Microsoft under its own terms and privacy statement.
6. **Microsoft OneDrive Integration (optional)**: If you sign in with your personal Microsoft account and enable automatic library backups or library sync, Luminous requests access only to its own OneDrive app folder (`Files.ReadWrite.AppFolder`) and uploads compressed snapshots of your library database (`Apps/Luminous/backups/*.lbak`) or per-device library state logs (`Apps/Luminous Music Player/sync/<device-id>/`) directly to your OneDrive account. Library sync includes music source metadata (WebDAV/Subsonic server names, URLs, usernames, and remote paths; OneDrive source folder IDs and paths; and local watched folder paths as suggestions, which may contain your OS account name), but **never** passwords or authentication tokens. Data in the OneDrive app folder is not end-to-end encrypted by Luminous. Nothing passes through a Luminous server, and your authentication tokens remain in your operating system's credential store.

Apart from the add-on purchase token in item 5, no personal identifiers or library telemetry are included in these external requests.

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

**Dernière mise à jour :** 5 octobre 2026

Luminous (« l'Application ») est conçu comme un lecteur audio local et axé sur le respect de la vie privée. Nous estimons que votre collection musicale, vos habitudes d'écoute et vos métadonnées personnelles vous appartiennent exclusivement.

---

#### 1. Collecte et utilisation des renseignements

Luminous ne collecte, ne conserve, ne transmet et ne monétise **aucune** donnée personnelle, analyse d'utilisation, témoin de suivi (cookie) ou télémétrie, sauf les requêtes facultatives liées aux thèmes additionnels décrites à la section 2.

* **Données locales** : Tous les index de bibliothèque musicale, listes de lecture, préréglages d'égaliseur, historiques d'écoute et préférences de l'application sont stockés localement sur votre appareil dans une base de données isolée.
* **Aucun compte utilisateur** : Luminous n'exige aucune inscription ni création de compte. Si vous choisissez de connecter un compte externe (tel que MusicBrainz ou ListenBrainz), les identifiants d'authentification et les jetons demeurent strictement sur votre appareil.

---

#### 2. Requêtes réseau et services externes

Luminous fonctionne hors ligne par défaut. Les requêtes réseau facultatives sont effectuées strictement pour fournir des fonctionnalités sollicitées par l'utilisateur :

1. **Recherche de pochettes et de métadonnées** : Si activé, l'application interroge des API web publiques (telles que l'API de recherche iTunes et MusicBrainz) pour récupérer les pochettes d'album ou les métadonnées de vos fichiers locaux.
2. **Recherche de paroles** : Lors de l'affichage des paroles de chansons, l'application récupère les paroles auprès de services publics (tels que LRCLIB et Lyrics.ovh).
3. **Mises à jour de l'application** : Lors de la recherche de mises à jour logicielles, l'application interroge GitHub Releases afin de déterminer si une version plus récente de Luminous est disponible.
4. **Intégrations MusicBrainz et ListenBrainz** : Si vous connectez votre compte MusicBrainz ou configurez le scrobbling, Luminous utilise uniquement cette connexion pour communiquer avec les API officielles de MusicBrainz et ListenBrainz. Vos identifiants et jetons restent strictement sur votre appareil, et vos données personnelles ne sont jamais suivies, collectées ou partagées.

5. **Thèmes additionnels (facultatif, version Microsoft Store seulement)** : Si vous achetez ou utilisez un thème additionnel, Luminous demande au Microsoft Store si vous le possédez. Pour le déverrouiller, Luminous transmet un jeton émis par Microsoft qui prouve votre achat au service de clés de Luminous (luminous-keys.esoltys.dev, hébergé chez Cloudflare), qui renvoie la clé de ce thème, puis télécharge le thème chiffré depuis luminous-addons.esoltys.dev. Le service de clés ne conserve aucun enregistrement de ces requêtes et aucun compte n'est créé. Comme pour toute requête Web, le fournisseur d'hébergement peut voir votre adresse IP. La clé est conservée sur votre appareil pendant 30 jours au plus, protégée pour votre compte Windows, de sorte que le service est sollicité environ une fois par mois. Les achats et le paiement sont entièrement gérés par Microsoft selon ses propres conditions et sa déclaration de confidentialité.

Hormis le jeton d'achat du point 5, aucun identifiant personnel ni aucune télémétrie de bibliothèque ne sont inclus dans ces requêtes externes.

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

**Zuletzt aktualisiert:** 5. Oktober 2026

Luminous („die Anwendung“) ist als lokal arbeitender, auf den Schutz der Privatsphäre ausgerichteter Audioplayer konzipiert. Wir sind der Überzeugung, dass Ihre Musiksammlung, Ihre Hörgewohnheiten und Ihre persönlichen Metadaten ausschließlich Ihnen gehören.

---

#### 1. Erhebung und Verwendung von Informationen

Luminous erhebt, speichert, überträgt oder vermarktet **keine** personenbezogenen Daten, Nutzungsanalysen, Tracking-Cookies oder Telemetriedaten, abgesehen von den optionalen Add-on-Anfragen, die in Abschnitt 2 beschrieben sind.

* **Lokale Daten**: Alle Mediathek-Indizes, Wiedergabelisten, Equalizer-Voreinstellungen, der Hörverlauf und die Anwendungseinstellungen werden lokal auf Ihrem Gerät in einer isolierten Datenbank gespeichert.
* **Keine Benutzerkonten**: Luminous erfordert keine Registrierung und kein Benutzerkonto. Wenn Sie optional ein externes Konto (etwa bei MusicBrainz oder ListenBrainz) verbinden, bleiben Anmeldedaten und Token ausschließlich auf Ihrem Gerät.

---

#### 2. Netzwerkanfragen und externe Dienste

Luminous arbeitet standardmäßig offline. Optionale Netzwerkanfragen erfolgen ausschließlich, um von Ihnen angeforderte Funktionen bereitzustellen:

1. **Suche nach Covern und Metadaten**: Wenn aktiviert, fragt die Anwendung öffentliche Web-APIs (wie die iTunes Search API und MusicBrainz) ab, um Albumcover oder Titel-Metadaten für Ihre lokalen Dateien abzurufen.
2. **Songtextsuche**: Beim Anzeigen von Songtexten ruft die Anwendung Texte von öffentlichen Diensten (wie LRCLIB und Lyrics.ovh) ab.
3. **Anwendungsaktualisierungen**: Bei der Suche nach Software-Updates fragt die Anwendung GitHub Releases ab, um festzustellen, ob eine neuere Version von Luminous verfügbar ist.
4. **MusicBrainz- und ListenBrainz-Integrationen**: Wenn Sie Ihr MusicBrainz-Konto verbinden oder Scrobbling einrichten, nutzt Luminous diese Verbindung ausschließlich zur Kommunikation mit den offiziellen MusicBrainz- und ListenBrainz-APIs. Ihre Anmeldedaten und Token bleiben ausschließlich auf Ihrem Gerät, und Ihre personenbezogenen Daten werden niemals nachverfolgt, erhoben oder weitergegeben.

5. **Add-on-Designs (optional, nur Microsoft-Store-Version)**: Wenn Sie ein Add-on-Design kaufen oder verwenden, fragt Luminous den Microsoft Store, ob Sie es besitzen. Zum Freischalten sendet Luminous ein von Microsoft ausgestelltes Token, das Ihren Kauf belegt, an den Schlüsseldienst von Luminous (luminous-keys.esoltys.dev, gehostet bei Cloudflare), der den Schlüssel für dieses Add-on zurückgibt, und lädt das verschlüsselte Add-on von luminous-addons.esoltys.dev herunter. Der Schlüsseldienst führt keine Aufzeichnungen über diese Anfragen, und es wird kein Konto erstellt. Wie bei jeder Webanfrage kann der Hosting-Anbieter Ihre IP-Adresse sehen. Der Schlüssel wird bis zu 30 Tage lang auf Ihrem Gerät gespeichert und für Ihr Windows-Benutzerkonto geschützt, sodass der Dienst etwa einmal im Monat angefragt wird. Käufe und Zahlungen werden vollständig von Microsoft nach dessen eigenen Bedingungen und Datenschutzbestimmungen abgewickelt.

Abgesehen vom Kauf-Token in Punkt 5 enthalten diese externen Anfragen keine persönlichen Kennungen und keine Mediathek-Telemetrie.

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

**Última actualización:** 5 de octubre de 2026

Luminous («la Aplicación») está diseñado como un reproductor de audio local y centrado en la privacidad. Creemos que su colección de música, sus hábitos de escucha y sus metadatos personales le pertenecen exclusivamente a usted.

---

#### 1. Recopilación y uso de la información

Luminous **no** recopila, almacena, transmite ni monetiza datos personales, análisis de uso, cookies de seguimiento ni telemetría, salvo las solicitudes opcionales de complementos descritas en la sección 2.

* **Datos locales**: Todos los índices de la biblioteca, las listas de reproducción, los ajustes preestablecidos del ecualizador, el historial de reproducción y las preferencias de la aplicación se almacenan localmente en su dispositivo, en una base de datos aislada.
* **Sin cuentas de usuario**: Luminous no exige registro ni creación de cuenta. Si decide conectar una cuenta externa (como MusicBrainz o ListenBrainz), las credenciales de autenticación y los tokens permanecen únicamente en su dispositivo.

---

#### 2. Solicitudes de red y servicios externos

Luminous funciona sin conexión de forma predeterminada. Las solicitudes de red opcionales se realizan estrictamente para ofrecer las funciones que usted solicita:

1. **Búsqueda de carátulas y metadatos**: Si está activada, la aplicación consulta API web públicas (como la API de búsqueda de iTunes y MusicBrainz) para obtener las carátulas de álbum o los metadatos de las canciones de sus archivos locales.
2. **Búsqueda de letras**: Al mostrar la letra de una canción, la aplicación obtiene las letras de servicios públicos (como LRCLIB y Lyrics.ovh).
3. **Actualizaciones de la aplicación**: Al buscar actualizaciones de software, la aplicación consulta GitHub Releases para determinar si hay una versión más reciente de Luminous disponible.
4. **Integraciones con MusicBrainz y ListenBrainz**: Si conecta su cuenta de MusicBrainz o configura el scrobbling, Luminous usa esta conexión únicamente para comunicarse con las API oficiales de MusicBrainz y ListenBrainz. Sus credenciales y tokens permanecen únicamente en su dispositivo, y sus datos personales nunca se rastrean, recopilan ni comparten.

5. **Temas complementarios (opcional, solo en la versión de Microsoft Store)**: Si compra o usa un tema complementario, Luminous pregunta a Microsoft Store si usted lo posee. Para desbloquearlo, Luminous envía un token emitido por Microsoft que acredita su compra al servicio de claves de Luminous (luminous-keys.esoltys.dev, alojado en Cloudflare), que devuelve la clave de ese complemento, y descarga el complemento cifrado desde luminous-addons.esoltys.dev. El servicio de claves no conserva ningún registro de estas solicitudes y no se crea ninguna cuenta. Como en cualquier solicitud web, el proveedor de alojamiento puede ver su dirección IP. La clave se conserva en su dispositivo hasta 30 días, protegida para su cuenta de usuario de Windows, por lo que se consulta al servicio aproximadamente una vez al mes. Las compras y los pagos los gestiona íntegramente Microsoft conforme a sus propias condiciones y su declaración de privacidad.

Salvo el token de compra del punto 5, estas solicitudes externas no incluyen identificadores personales ni telemetría de la biblioteca.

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

**Ultimo aggiornamento:** 5 ottobre 2026

Luminous («l'Applicazione») è progettato come un lettore audio locale e attento alla privacy. Riteniamo che la collezione musicale, le abitudini di ascolto e i metadati personali appartengano esclusivamente all'utente.

---

#### 1. Raccolta e uso delle informazioni

Luminous **non** raccoglie, conserva, trasmette né monetizza dati personali, analisi di utilizzo, cookie di tracciamento o telemetria, ad eccezione delle richieste facoltative relative ai temi aggiuntivi descritte nella sezione 2.

* **Dati locali**: Tutti gli indici della libreria, le playlist, i preset dell'equalizzatore, la cronologia di ascolto e le preferenze dell'applicazione sono archiviati localmente sul dispositivo dell'utente in un database isolato.
* **Nessun account utente**: Luminous non richiede registrazione né creazione di un account. Se l'utente sceglie di collegare un account esterno (come MusicBrainz o ListenBrainz), le credenziali di autenticazione e i token restano esclusivamente sul dispositivo.

---

#### 2. Richieste di rete e servizi esterni

Luminous funziona per impostazione predefinita offline. Le richieste di rete facoltative sono effettuate esclusivamente per fornire le funzioni richieste dall'utente:

1. **Ricerca di copertine e metadati**: Se attivata, l'applicazione interroga API web pubbliche (come l'API di ricerca di iTunes e MusicBrainz) per recuperare le copertine degli album o i metadati dei brani relativi ai file locali.
2. **Ricerca dei testi**: Quando visualizza i testi dei brani, l'applicazione li recupera da servizi pubblici (come LRCLIB e Lyrics.ovh).
3. **Aggiornamenti dell'applicazione**: Quando cerca aggiornamenti del software, l'applicazione interroga GitHub Releases per stabilire se è disponibile una versione più recente di Luminous.
4. **Integrazioni con MusicBrainz e ListenBrainz**: Se l'utente collega il proprio account MusicBrainz o configura lo scrobbling, Luminous usa questa connessione esclusivamente per comunicare con le API ufficiali di MusicBrainz e ListenBrainz. Le credenziali e i token restano esclusivamente sul dispositivo e i dati personali non vengono mai tracciati, raccolti o condivisi.

5. **Temi aggiuntivi (facoltativi, solo versione Microsoft Store)**: Se l'utente acquista o usa un tema aggiuntivo, Luminous chiede al Microsoft Store se ne è in possesso. Per sbloccarlo, Luminous invia un token emesso da Microsoft che comprova l'acquisto al servizio di chiavi di Luminous (luminous-keys.esoltys.dev, ospitato su Cloudflare), che restituisce la chiave di quel componente, e scarica il componente cifrato da luminous-addons.esoltys.dev. Il servizio di chiavi non conserva alcuna registrazione di queste richieste e non viene creato alcun account. Come per qualsiasi richiesta web, il fornitore di hosting può vedere l'indirizzo IP. La chiave è conservata sul dispositivo per un massimo di 30 giorni, protetta per l'account utente di Windows, per cui il servizio viene interpellato circa una volta al mese. Acquisti e pagamenti sono gestiti interamente da Microsoft secondo i propri termini e la propria informativa sulla privacy.

Ad eccezione del token di acquisto del punto 5, queste richieste esterne non includono identificatori personali né telemetria della libreria.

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

**Последнее обновление:** 5 октября 2026 г.

Luminous («Приложение») разработан как локальный аудиопроигрыватель, ориентированный на защиту частной жизни. Мы считаем, что ваша музыкальная коллекция, ваши привычки прослушивания и ваши личные метаданные принадлежат исключительно вам.

---

#### 1. Сбор и использование информации

Luminous **не** собирает, не хранит, не передаёт и не монетизирует персональные данные, аналитику использования, файлы cookie для отслеживания и телеметрию, за исключением необязательных запросов, связанных с темами-дополнениями и описанных в разделе 2.

* **Локальные данные**: Все индексы библиотеки, списки воспроизведения, пресеты эквалайзера, история прослушивания и настройки приложения хранятся локально на вашем устройстве в изолированной базе данных.
* **Без учётных записей**: Luminous не требует регистрации и создания учётной записи. Если вы по желанию подключаете внешнюю учётную запись (например, MusicBrainz или ListenBrainz), данные для входа и токены остаются исключительно на вашем устройстве.

---

#### 2. Сетевые запросы и внешние сервисы

По умолчанию Luminous работает офлайн. Необязательные сетевые запросы выполняются строго для предоставления запрошенных вами функций:

1. **Поиск обложек и метаданных**: если функция включена, приложение обращается к общедоступным веб-API (таким как iTunes Search API и MusicBrainz), чтобы получить обложки альбомов или метаданные песен для ваших локальных файлов.
2. **Поиск текстов песен**: при отображении текстов приложение загружает их из общедоступных сервисов (таких как LRCLIB и Lyrics.ovh).
3. **Обновления приложения**: при проверке обновлений приложение обращается к GitHub Releases, чтобы определить, доступна ли более новая версия Luminous.
4. **Интеграции с MusicBrainz и ListenBrainz**: если вы подключаете учётную запись MusicBrainz или настраиваете скробблинг, Luminous использует это подключение только для связи с официальными API MusicBrainz и ListenBrainz. Ваши данные для входа и токены остаются исключительно на вашем устройстве, а ваши персональные данные никогда не отслеживаются, не собираются и не передаются.

5. **Темы-дополнения (необязательно, только версия из Microsoft Store)**: если вы покупаете или используете тему-дополнение, Luminous спрашивает у Microsoft Store, есть ли она у вас. Чтобы разблокировать её, Luminous отправляет выданный Microsoft токен, подтверждающий вашу покупку, в сервис ключей Luminous (luminous-keys.esoltys.dev, размещён в Cloudflare), который возвращает ключ для этого дополнения, и загружает зашифрованное дополнение с luminous-addons.esoltys.dev. Сервис ключей не ведёт учёта этих запросов, и учётная запись не создаётся. Как и при любом веб-запросе, хостинг-провайдер может видеть ваш IP-адрес. Ключ хранится на вашем устройстве не более 30 дней и защищён для вашей учётной записи Windows, поэтому обращение к сервису происходит примерно раз в месяц. Покупки и оплату полностью обрабатывает Microsoft в соответствии со своими условиями и заявлением о конфиденциальности.

За исключением токена покупки из пункта 5, эти внешние запросы не содержат персональных идентификаторов и телеметрии библиотеки.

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

**Останнє оновлення:** 5 жовтня 2026 р.

Luminous («Застосунок») розроблено як локальний аудіоплеєр, зорієнтований на захист приватності. Ми вважаємо, що ваша музична колекція, ваші звички прослуховування та ваші особисті метадані належать виключно вам.

---

#### 1. Збирання та використання інформації

Luminous **не** збирає, не зберігає, не передає і не монетизує персональні дані, аналітику використання, файли cookie для стеження чи телеметрію, окрім необов’язкових запитів, пов’язаних із темами-доповненнями, що описані в розділі 2.

* **Локальні дані**: Усі індекси бібліотеки, списки відтворення, пресети еквалайзера, історія прослуховування та налаштування застосунку зберігаються локально на вашому пристрої в ізольованій базі даних.
* **Без облікових записів**: Luminous не вимагає реєстрації чи створення облікового запису. Якщо ви за бажанням підключаєте зовнішній обліковий запис (наприклад, MusicBrainz або ListenBrainz), дані для входу та токени залишаються виключно на вашому пристрої.

---

#### 2. Мережеві запити та зовнішні сервіси

За замовчуванням Luminous працює офлайн. Необов’язкові мережеві запити виконуються суворо для надання функцій, які ви запитуєте:

1. **Пошук обкладинок і метаданих**: якщо цю функцію ввімкнено, застосунок звертається до загальнодоступних веб-API (таких як iTunes Search API і MusicBrainz), щоб отримати обкладинки альбомів або метадані пісень для ваших локальних файлів.
2. **Пошук текстів пісень**: під час показу текстів застосунок завантажує їх із загальнодоступних сервісів (таких як LRCLIB і Lyrics.ovh).
3. **Оновлення застосунку**: під час перевірки оновлень застосунок звертається до GitHub Releases, щоб визначити, чи доступна новіша версія Luminous.
4. **Інтеграції з MusicBrainz і ListenBrainz**: якщо ви підключаєте обліковий запис MusicBrainz або налаштовуєте скроблінг, Luminous використовує це підключення лише для зв’язку з офіційними API MusicBrainz і ListenBrainz. Ваші дані для входу та токени залишаються виключно на вашому пристрої, а ваші персональні дані ніколи не відстежуються, не збираються і не передаються.

5. **Теми-доповнення (необов’язково, лише версія з Microsoft Store)**: якщо ви купуєте або використовуєте тему-доповнення, Luminous запитує в Microsoft Store, чи є вона у вас. Щоб розблокувати її, Luminous надсилає виданий Microsoft токен, що підтверджує вашу покупку, до сервісу ключів Luminous (luminous-keys.esoltys.dev, розміщений у Cloudflare), який повертає ключ для цього доповнення, і завантажує зашифроване доповнення з luminous-addons.esoltys.dev. Сервіс ключів не веде обліку цих запитів, і обліковий запис не створюється. Як і під час будь-якого вебзапиту, хостинг-провайдер може бачити вашу IP-адресу. Ключ зберігається на вашому пристрої не довше ніж 30 днів і захищений для вашого облікового запису Windows, тож звернення до сервісу відбувається приблизно раз на місяць. Покупки та оплату повністю обробляє Microsoft відповідно до власних умов і заяви про конфіденційність.

Окрім токена покупки з пункту 5, ці зовнішні запити не містять персональних ідентифікаторів і телеметрії бібліотеки.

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

**Última atualização:** 5 de outubro de 2026

O Luminous ("o Aplicativo") foi projetado como um reprodutor de áudio local-first e focado em privacidade. Acreditamos que sua coleção de músicas, seus hábitos de escuta e seus metadados pessoais pertencem exclusivamente a você.

---

#### 1. Coleta e Uso de Informações

O Luminous **não** coleta, armazena, transmite ou monetiza quaisquer dados pessoais, análises de uso, cookies de rastreamento ou telemetria, exceto pelas solicitações opcionais de complementos descritas na seção 2.

* **Dados Locais**: Todos os índices da biblioteca de músicas, playlists, predefinições do equalizador, histórico de reprodução e preferências do aplicativo são armazenados localmente no seu dispositivo em um banco de dados isolado.
* **Sem Contas de Usuário**: O Luminous não exige cadastro nem criação de conta. Se você optar por conectar uma conta externa (como MusicBrainz ou ListenBrainz), suas credenciais de autenticação e tokens permanecerão exclusivamente no seu dispositivo.

---

#### 2. Solicitações de Rede e Serviços Externos

O Luminous opera off-line por padrão. Solicitações de rede opcionais são feitas estritamente para fornecer recursos solicitados pelo usuário:

1. **Busca de Capas e Metadados**: Quando ativado, o aplicativo consulta APIs públicas na web (como a iTunes Search API e o MusicBrainz) para obter capas de álbuns ou metadados de faixas para seus arquivos locais.
2. **Busca de Letras**: Ao exibir letras de músicas, o aplicativo obtém as letras de serviços públicos (como LRCLIB e Lyrics.ovh).
3. **Atualizações do Aplicativo**: Ao verificar atualizações de software, o aplicativo consulta o GitHub Releases para verificar se há uma versão mais recente do Luminous disponível.
4. **Integrações com MusicBrainz e ListenBrainz**: Se você conectar sua conta do MusicBrainz ou configurar o scrobbling, o Luminous utilizará essa conexão apenas para se comunicar com as APIs oficiais do MusicBrainz e do ListenBrainz. Suas credenciais e tokens permanecem exclusivamente no seu dispositivo, e seus dados pessoais nunca são rastreados, coletados ou compartilhados.

5. **Temas complementares (opcional, apenas na versão da Microsoft Store)**: Se você comprar ou usar um tema complementar, o Luminous consulta a Microsoft Store para verificar se você o possui. Para desbloqueá-lo, o Luminous envia um token emitido pela Microsoft que comprova sua compra ao serviço de chaves do Luminous (luminous-keys.esoltys.dev, hospedado na Cloudflare), que retorna a chave daquele complemento e baixa o pacote criptografado de luminous-addons.esoltys.dev. O serviço de chaves não mantém registro dessas solicitações e nenhuma conta é criada. Como em qualquer solicitação na web, o provedor de hospedagem pode visualizar seu endereço IP. A chave é armazenada no seu dispositivo por até 30 dias, protegida para sua conta de usuário do Windows, de modo que o serviço é consultado aproximadamente uma vez por mês. Compras e pagamentos são processados integralmente pela Microsoft sob seus próprios termos e declaração de privacidade.

Além do token de compra de complemento no item 5, nenhum identificador pessoal ou telemetria da biblioteca é incluído nessas solicitações externas.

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

**अंतिम अद्यतन:** 5 अक्तूबर 2026

Luminous ("एप्लिकेशन") को स्थानीय-प्रथम (local-first), गोपनीयता-केंद्रित ऑडियो प्लेयर के रूप में डिज़ाइन किया गया है। हमारा मानना है कि आपका संगीत संग्रह, सुनने की आदतें और व्यक्तिगत मेटाडेटा पूरी तरह केवल आपके हैं।

---

#### 1. जानकारी का संग्रह और उपयोग

अनुभाग 2 में वर्णित वैकल्पिक ऐड-ऑन अनुरोधों को छोड़कर, Luminous कोई भी व्यक्तिगत डेटा, उपयोग विश्लेषण, ट्रैकिंग कुकीज़ या टेलीमेट्री एकत्र, संग्रहीत, प्रसारित या मौद्रीकृत **नहीं** करता है।

* **स्थानीय डेटा**: सभी संगीत लाइब्रेरी अनुक्रमणिकाएँ, प्लेलिस्ट, इक्वलाइज़र प्रीसेट, सुनने का इतिहास और एप्लिकेशन प्राथमिकताएँ आपके डिवाइस पर एक पृथक डेटाबेस में स्थानीय रूप से संग्रहीत की जाती हैं।
* **कोई उपयोगकर्ता खाता नहीं**: Luminous को उपयोगकर्ता पंजीकरण या खाता बनाने की आवश्यकता नहीं है। यदि आप वैकल्पिक रूप से किसी बाहरी खाते (जैसे MusicBrainz या ListenBrainz) को कनेक्ट करना चुनते हैं, तो प्रमाणीकरण क्रेडेंशियल और टोकन पूरी तरह आपके डिवाइस पर रहते हैं।

---

#### 2. नेटवर्क अनुरोध और बाहरी सेवाएँ

Luminous डिफ़ॉल्ट रूप से ऑफ़लाइन काम करता है। वैकल्पिक नेटवर्क अनुरोध केवल उपयोगकर्ता द्वारा अनुरोधित सुविधाएँ प्रदान करने के लिए किए जाते हैं:

1. **कवर आर्ट और मेटाडेटा खोज**: यदि सक्षम हो, तो एप्लिकेशन आपकी स्थानीय फ़ाइलों के लिए एल्बम आर्टवर्क या ट्रैक मेटाडेटा प्राप्त करने हेतु सार्वजनिक वेब API (जैसे iTunes Search API और MusicBrainz) से पूछताछ करता है।
2. **बोल खोज**: गीत के बोल दिखाते समय, एप्लिकेशन सार्वजनिक सेवाओं (जैसे LRCLIB और Lyrics.ovh) से बोल प्राप्त करता है।
3. **एप्लिकेशन अपडेट**: सॉफ़्टवेयर अपडेट की जाँच करते समय, एप्लिकेशन यह जानने के लिए GitHub Releases से पूछताछ करता है कि Luminous का कोई नया संस्करण उपलब्ध है या नहीं।
4. **MusicBrainz और ListenBrainz एकीकरण**: यदि आप अपना MusicBrainz खाता कनेक्ट करते हैं या स्क्रॉबलिंग कॉन्फ़िगर करते हैं, तो Luminous इस कनेक्शन का उपयोग केवल आधिकारिक MusicBrainz और ListenBrainz API से संवाद करने के लिए करता है। आपके क्रेडेंशियल और टोकन पूरी तरह आपके डिवाइस पर रहते हैं, और आपका व्यक्तिगत डेटा कभी ट्रैक, एकत्र या साझा नहीं किया जाता।

5. **ऐड-ऑन थीम (वैकल्पिक, केवल Microsoft Store संस्करण)**: यदि आप कोई ऐड-ऑन थीम खरीदते या उपयोग करते हैं, तो Luminous Microsoft Store से पूछता है कि क्या वह आपके पास है। इसे अनलॉक करने के लिए, Luminous Microsoft द्वारा जारी एक टोकन, जो आपकी खरीदारी को प्रमाणित करता है, Luminous की कुंजी सेवा (luminous-keys.esoltys.dev, Cloudflare पर होस्टेड) को भेजता है, जो उस ऐड-ऑन की कुंजी लौटाती है, और एन्क्रिप्टेड ऐड-ऑन को luminous-addons.esoltys.dev से डाउनलोड करता है। कुंजी सेवा इन अनुरोधों का कोई रिकॉर्ड नहीं रखती और कोई खाता नहीं बनाया जाता। किसी भी वेब अनुरोध की तरह, होस्टिंग प्रदाता आपका IP पता देख सकता है। यह कुंजी आपके डिवाइस पर 30 दिनों तक सहेजी जाती है, और आपके Windows उपयोगकर्ता खाते के लिए सुरक्षित रहती है, इसलिए सेवा से लगभग महीने में एक बार पूछा जाता है। खरीदारी और भुगतान पूरी तरह Microsoft द्वारा उसकी अपनी शर्तों और गोपनीयता कथन के अंतर्गत सँभाले जाते हैं।

आइटम 5 में वर्णित ऐड-ऑन खरीद टोकन को छोड़कर, इन बाहरी अनुरोधों में कोई भी व्यक्तिगत पहचानकर्ता या लाइब्रेरी टेलीमेट्री शामिल नहीं होती।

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

**最后更新日期：** 2026年10月5日

Luminous（以下简称“本应用”）旨在成为一款本地优先、注重隐私保护的音频播放器。我们坚信，您的音乐收藏、聆听习惯以及个人元数据完全属于您自己。

---

#### 1. 信息收集与使用

除第 2 节所述的可选附加组件请求外，Luminous **不会**收集、存储、传输或变现任何个人数据、使用情况分析、跟踪 Cookie 或遥测信息。

* **本地数据**：所有音乐媒体库索引、播放列表、均衡器预设、聆听历史和应用偏好设置均存储在您本地设备的独立数据库中。
* **无需用户账号**：Luminous 不要求用户注册或创建账号。如果您自愿选择连接外部账号（例如 MusicBrainz 或 ListenBrainz），身份验证凭据和令牌将严格保留在您的设备上。

---

#### 2. 网络请求与外部服务

Luminous 默认离线运行。仅在提供用户主动请求的功能时，才会发起以下可选网络请求：

1. **封面与元数据查询**：如已启用，本应用会查询公共 Web API（例如 iTunes Search API 和 MusicBrainz），为您的本地文件检索专辑封面或曲目元数据。
2. **歌词搜索**：在显示歌曲歌词时，本应用会从公共服务（例如 LRCLIB 和 Lyrics.ovh）获取歌词。
3. **应用更新**：检查软件更新时，本应用会查询 GitHub Releases 以确定是否有更新版本的 Luminous 可用。
4. **MusicBrainz 与 ListenBrainz 集成**：如果您连接了 MusicBrainz 账号或配置了 Scrobble 同步，Luminous 仅使用该连接与官方 MusicBrainz 和 ListenBrainz API 通信。您的凭据和令牌严格保留在您的设备上，您的个人数据绝不会被跟踪、收集或共享。

5. **附加主题（可选，仅限 Microsoft Store 版本）**：如果您购买或使用附加主题，Luminous 会向 Microsoft Store 查询您是否拥有该主题。为解锁主题，Luminous 会将 Microsoft 签发的购买凭证令牌发送至 Luminous 的密钥服务（luminous-keys.esoltys.dev，托管于 Cloudflare），该服务会返回对应附加组件的密钥，随后从 luminous-addons.esoltys.dev 下载加密的附加组件包。密钥服务不会留存这些请求的记录，也不会创建任何账号。与所有网络请求一样，托管服务提供商可以看到您的 IP 地址。该密钥会在您的设备上保留最多 30 天，并受您的 Windows 用户账号保护，因此大约每月只需向服务验证一次。购买与付款流程完全由 Microsoft 依据其自身条款和隐私声明处理。

除第 5 项中的附加组件购买令牌外，这些外部请求均不包含任何个人身份标识符或媒体库遥测数据。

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

**آخر تحديث:** 5 أكتوبر 2026

صُمّم Luminous («التطبيق») ليكون مشغل صوتيات يعتمد على التخزين المحلي أولًا ويركّز على الخصوصية. ونحن نؤمن بأن مجموعتكم الموسيقية وعادات استماعكم وبياناتكم الوصفية الشخصية تخصّكم وحدكم.

---

#### 1. جمع المعلومات واستخدامها

لا يقوم Luminous **بجمع** أو تخزين أو نقل أو استثمار أي بيانات شخصية أو تحليلات استخدام أو ملفات تعريف ارتباط للتتبع أو بيانات قياس استخدام (Telemetry)، باستثناء طلبات الإضافات الاختيارية الموضحة في القسم 2.

* **البيانات المحلية**: تُخزَّن جميع فهارس مكتبة الموسيقى وقوائم التشغيل والإعدادات المسبقة لمعادل الصوت وسجل الاستماع وتفضيلات التطبيق محليًا على جهازكم في قاعدة بيانات معزولة.
* **عدم وجود حسابات مستخدمين**: لا يتطلب Luminous تسجيل مستخدم أو إنشاء حساب. وإذا اخترتم طوعًا ربط حساب خارجي (مثل MusicBrainz أو ListenBrainz)، تظل بيانات اعتماد المصادقة والرموز المميزة محفوظة على جهازكم حصرًا.

---

#### 2. طلبات الشبكة والخدمات الخارجية

يعمل Luminous دون اتصال بالإنترنت افتراضيًا. ولا تُجرى طلبات الشبكة الاختيارية إلا لتقديم الميزات التي يطلبها المستخدم:

1. **البحث عن صور الأغلفة والبيانات الوصفية**: عند التفعيل، يستعلم التطبيق من واجهات برمجة تطبيقات ويب عامة (مثل iTunes Search API وMusicBrainz) لاسترداد صور أغلفة الألبومات أو البيانات الوصفية للمسارات الخاصة بملفاتكم المحلية.
2. **البحث عن كلمات الأغاني**: عند عرض كلمات الأغاني، يجلب التطبيق الكلمات من خدمات عامة (مثل LRCLIB وLyrics.ovh).
3. **تحديثات التطبيق**: عند التحقق من وجود تحديثات للبرنامج، يستعلم التطبيق من GitHub Releases لمعرفة ما إذا كان هناك إصدار أحدث من Luminous متاحًا.
4. **تكاملات MusicBrainz وListenBrainz**: إذا ربطتم حسابكم في MusicBrainz أو ضبطتم تسجيل الاستماع، يستخدم Luminous هذا الاتصال للتواصل مع واجهات برمجة التطبيقات الرسمية لـ MusicBrainz وListenBrainz فقط. وتظل بيانات اعتمادكم ورموزكم على جهازكم حصرًا، ولا يتم تتبّع بياناتكم الشخصية أو جمعها أو مشاركتها مطلقًا.

5. **سمات الإضافات (اختيارية، إصدار Microsoft Store فقط)**: إذا اشتريتم سمة إضافة أو استخدمتموها، يستعلم Luminous من Microsoft Store عمّا إذا كنتم تملكونها. ولفك قفلها، يرسل Luminous رمزًا صادرًا عن Microsoft يثبت شراءكم إلى خدمة مفاتيح Luminous (luminous-keys.esoltys.dev، المستضافة على Cloudflare)، والتي تُعيد مفتاح تلك الإضافة، ثم يُنزِّل الإضافة المشفرة من luminous-addons.esoltys.dev. لا تحتفظ خدمة المفاتيح بسجل لهذه الطلبات ولا يتم إنشاء أي حساب. وكما هو الحال مع أي طلب ويب، يمكن لمزود الاستضافة رؤية عنوان IP الخاص بكم. ويُحفَظ المفتاح على جهازكم لمدة تصل إلى 30 يومًا، محميًا لحساب مستخدم Windows الخاص بكم، بحيث لا يُستعلم من الخدمة إلا نحو مرة واحدة شهريًا. وتتولى Microsoft بالكامل عمليات الشراء والدفع وفق شروطها وبيان الخصوصية الخاص بها.

باستثناء رمز شراء الإضافة في البند 5، لا تتضمن هذه الطلبات الخارجية أي معرّفات شخصية أو بيانات قياس استخدام للمكتبة.

---

#### 3. تخزين البيانات وأمنها

نظرًا لأن جميع بيانات التطبيق تُحفَظ محليًا على نظام التشغيل لديكم، يخضع تأمين بياناتكم لإعدادات الأمان والأذونات الخاصة بجهازكم. وتؤدي إزالة تثبيت Luminous إلى إزالة ذاكرات التخزين المؤقت المحلية للتطبيق وفق معايير النظام.

---

#### 4. التواصل والدعم

إذا كانت لديكم أسئلة حول سياسة الخصوصية هذه أو حول Luminous، يرجى فتح مشكلة (issue) على GitHub:
* **المستودع**: [github.com/esoltys/luminous](https://github.com/esoltys/luminous)
* **المؤلف**: Eric James Soltys

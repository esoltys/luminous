// The words the website adds around the guide, in each of its languages. The
// guide's own words stay in docs/user-guide/.

interface Strings {
  /** The language's own name, for the language menu. */
  name: string;
  contact: string;
  preview: string;
  contents: string;
  language: string;
  theme: string;
  skip: string;
  close: string;
  onThisPage: string;
  previous: string;
  next: string;
  /** Names the previous and next links as a group. */
  pager: string;
  search: string;
  noResults: string;
  searchUnavailable: string;
  /** The result count, by plural category; "{n}" is the number. */
  results: Partial<Record<Intl.LDMLPluralRule, string>> & { other: string };
}

const STRINGS: Record<string, Strings> = {
  en: {
    name: "English",
    contact: "Contact",
    preview: "Preview",
    contents: "Contents",
    language: "Language",
    theme: "Switch color theme",
    skip: "Skip to content",
    close: "Close",
    onThisPage: "On this page",
    previous: "Previous",
    next: "Next",
    pager: "More sections",
    search: "Search the guide",
    noResults: "No results",
    searchUnavailable: "Search could not load. Check your connection and try again.",
    results: {
      one: "{n} result",
      other: "{n} results",
    },
  },
  fr: {
    name: "Français",
    contact: "Nous joindre",
    preview: "Aperçu",
    contents: "Table des matières",
    language: "Langue",
    theme: "Changer de thème de couleurs",
    skip: "Passer au contenu",
    close: "Fermer",
    onThisPage: "Sur cette page",
    previous: "Précédent",
    next: "Suivant",
    pager: "Sections voisines",
    search: "Rechercher dans le guide",
    noResults: "Aucun résultat",
    searchUnavailable: "La recherche n’a pas pu se charger. Vérifiez votre connexion et réessayez.",
    results: {
      one: "{n} résultat",
      other: "{n} résultats",
    },
  },
  de: {
    name: "Deutsch",
    contact: "Kontakt",
    preview: "Vorschau",
    contents: "Inhalt",
    language: "Sprache",
    theme: "Farbschema wechseln",
    skip: "Zum Inhalt springen",
    close: "Schließen",
    onThisPage: "Auf dieser Seite",
    previous: "Zurück",
    next: "Weiter",
    pager: "Weitere Abschnitte",
    search: "Handbuch durchsuchen",
    noResults: "Keine Treffer",
    searchUnavailable:
      "Die Suche konnte nicht geladen werden. Prüfe deine Verbindung und versuche es noch einmal.",
    results: {
      other: "{n} Treffer",
    },
  },
  es: {
    name: "Español",
    contact: "Contacto",
    preview: "Vista previa",
    contents: "Contenido",
    language: "Idioma",
    theme: "Cambiar el tema de color",
    skip: "Saltar al contenido",
    close: "Cerrar",
    onThisPage: "En esta página",
    previous: "Anterior",
    next: "Siguiente",
    pager: "Más secciones",
    search: "Buscar en la guía",
    noResults: "No hay resultados",
    searchUnavailable: "No se pudo cargar la búsqueda. Comprueba tu conexión e inténtalo de nuevo.",
    results: {
      one: "{n} resultado",
      other: "{n} resultados",
    },
  },
  it: {
    name: "Italiano",
    contact: "Contatti",
    preview: "Anteprima",
    contents: "Indice",
    language: "Lingua",
    theme: "Cambia tema colore",
    skip: "Vai al contenuto",
    close: "Chiudi",
    onThisPage: "In questa pagina",
    previous: "Precedente",
    next: "Successivo",
    pager: "Altre sezioni",
    search: "Cerca nella guida",
    noResults: "Nessun risultato",
    searchUnavailable: "Impossibile caricare la ricerca. Controlla la connessione e riprova.",
    results: {
      one: "{n} risultato",
      other: "{n} risultati",
    },
  },
  ru: {
    name: "Русский",
    contact: "Связаться",
    preview: "Предварительная версия",
    contents: "Содержание",
    language: "Язык",
    theme: "Сменить цветовую тему",
    skip: "Перейти к содержимому",
    close: "Закрыть",
    onThisPage: "На этой странице",
    previous: "Назад",
    next: "Далее",
    pager: "Другие разделы",
    search: "Поиск по руководству",
    noResults: "Ничего не найдено",
    searchUnavailable: "Не удалось загрузить поиск. Проверьте подключение и попробуйте ещё раз.",
    results: {
      one: "{n} результат",
      few: "{n} результата",
      many: "{n} результатов",
      other: "{n} результата",
    },
  },
  uk: {
    name: "Українська",
    contact: "Зв'язатися",
    preview: "Попередня версія",
    contents: "Зміст",
    language: "Мова",
    theme: "Змінити колірну тему",
    skip: "Перейти до вмісту",
    close: "Закрити",
    onThisPage: "На цій сторінці",
    previous: "Назад",
    next: "Далі",
    pager: "Інші розділи",
    search: "Пошук у посібнику",
    noResults: "Нічого не знайдено",
    searchUnavailable: "Не вдалося завантажити пошук. Перевірте з’єднання та спробуйте ще раз.",
    results: {
      one: "{n} результат",
      few: "{n} результати",
      many: "{n} результатів",
      other: "{n} результату",
    },
  },
  pt: {
    name: "Português",
    contact: "Contato",
    preview: "Prévia",
    contents: "Sumário",
    language: "Idioma",
    theme: "Alternar tema de cores",
    skip: "Pular para o conteúdo",
    close: "Fechar",
    onThisPage: "Nesta página",
    previous: "Anterior",
    next: "Próximo",
    pager: "Mais seções",
    search: "Pesquisar no guia",
    noResults: "Nenhum resultado",
    searchUnavailable:
      "Não foi possível carregar a pesquisa. Verifique sua conexão e tente novamente.",
    results: {
      one: "{n} resultado",
      other: "{n} resultados",
    },
  },
  hi: {
    name: "हिन्दी",
    contact: "संपर्क करें",
    preview: "पूर्वावलोकन",
    contents: "विषय-सूची",
    language: "भाषा",
    theme: "रंग थीम बदलें",
    skip: "सामग्री पर जाएँ",
    close: "बंद करें",
    onThisPage: "इस पेज पर",
    previous: "पिछला",
    next: "अगला",
    pager: "और अनुभाग",
    search: "मार्गदर्शिका में खोजें",
    noResults: "कोई नतीजा नहीं मिला",
    searchUnavailable: "खोज लोड नहीं हो सकी। अपना कनेक्शन जाँचें और फिर से कोशिश करें।",
    results: {
      one: "{n} नतीजा",
      other: "{n} नतीजे",
    },
  },
  zh: {
    name: "简体中文",
    contact: "联系我们",
    preview: "预览",
    contents: "目录",
    language: "语言",
    theme: "切换颜色主题",
    skip: "跳到正文",
    close: "关闭",
    onThisPage: "本页内容",
    previous: "上一节",
    next: "下一节",
    pager: "更多章节",
    search: "搜索指南",
    noResults: "没有结果",
    searchUnavailable: "无法加载搜索。请检查网络连接后重试。",
    results: {
      other: "{n} 条结果",
    },
  },
  ar: {
    name: "العربية",
    contact: "اتصل بنا",
    preview: "معاينة",
    contents: "المحتويات",
    language: "اللغة",
    theme: "تبديل سمة الألوان",
    skip: "تخطَّ إلى المحتوى",
    close: "إغلاق",
    onThisPage: "في هذه الصفحة",
    previous: "السابق",
    next: "التالي",
    pager: "أقسام أخرى",
    search: "ابحث في الدليل",
    noResults: "لا توجد نتائج",
    searchUnavailable: "تعذّر تحميل البحث. تحقّق من اتصالك ثم حاول مرة أخرى.",
    results: {
      one: "نتيجة واحدة",
      two: "نتيجتان",
      few: "{n} نتائج",
      many: "{n} نتيجة",
      other: "{n} نتيجة",
    },
  },
};

export function stringsFor(code: string): Strings {
  const strings = STRINGS[code];
  if (!strings) throw new Error(`No website strings for the "${code}" guide`);
  return strings;
}

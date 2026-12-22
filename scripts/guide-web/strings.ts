// The words the website adds around the guide, in each of its languages. The
// guide's own words stay in docs/user-guide/.

interface Strings {
  /** The language's own name, for the language menu. */
  name: string;
  preview: string;
  contents: string;
  language: string;
  theme: string;
  skip: string;
}

const STRINGS: Record<string, Strings> = {
  en: {
    name: "English",
    preview: "Preview",
    contents: "Contents",
    language: "Language",
    theme: "Switch color theme",
    skip: "Skip to content",
  },
  fr: {
    name: "Français",
    preview: "Aperçu",
    contents: "Table des matières",
    language: "Langue",
    theme: "Changer de thème de couleurs",
    skip: "Passer au contenu",
  },
  de: {
    name: "Deutsch",
    preview: "Vorschau",
    contents: "Inhalt",
    language: "Sprache",
    theme: "Farbschema wechseln",
    skip: "Zum Inhalt springen",
  },
  es: {
    name: "Español",
    preview: "Vista previa",
    contents: "Contenido",
    language: "Idioma",
    theme: "Cambiar el tema de color",
    skip: "Saltar al contenido",
  },
  it: {
    name: "Italiano",
    preview: "Anteprima",
    contents: "Indice",
    language: "Lingua",
    theme: "Cambia tema colore",
    skip: "Vai al contenuto",
  },
  ru: {
    name: "Русский",
    preview: "Предварительная версия",
    contents: "Содержание",
    language: "Язык",
    theme: "Сменить цветовую тему",
    skip: "Перейти к содержимому",
  },
  uk: {
    name: "Українська",
    preview: "Попередня версія",
    contents: "Зміст",
    language: "Мова",
    theme: "Змінити колірну тему",
    skip: "Перейти до вмісту",
  },
  pt: {
    name: "Português",
    preview: "Prévia",
    contents: "Sumário",
    language: "Idioma",
    theme: "Alternar tema de cores",
    skip: "Pular para o conteúdo",
  },
  hi: {
    name: "हिन्दी",
    preview: "पूर्वावलोकन",
    contents: "विषय-सूची",
    language: "भाषा",
    theme: "रंग थीम बदलें",
    skip: "सामग्री पर जाएँ",
  },
  zh: {
    name: "简体中文",
    preview: "预览",
    contents: "目录",
    language: "语言",
    theme: "切换颜色主题",
    skip: "跳到正文",
  },
  ar: {
    name: "العربية",
    preview: "معاينة",
    contents: "المحتويات",
    language: "اللغة",
    theme: "تبديل سمة الألوان",
    skip: "تخطَّ إلى المحتوى",
  },
};

export function stringsFor(code: string): Strings {
  const strings = STRINGS[code];
  if (!strings) throw new Error(`No website strings for the "${code}" guide`);
  return strings;
}
